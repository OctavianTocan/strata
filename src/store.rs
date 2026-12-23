//! Everything Strata remembers, in one SQLite file: `~/.strata/strata.db`.
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex, time::{SystemTime, UNIX_EPOCH}};
use tokio::sync::watch;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

/// One line on the timeline. `seq` grows with every change, so a phone only asks for what is newer.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Entry {
    pub seq: i64,
    pub id: String,
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub summary: String,
    pub project: String,
    pub category: String,
    /// "Screen", "Codex", "Claude", "T3 Code", or where imported entries came from.
    pub source: String,
    /// The AIs that ran in a T3 Code conversation, as T3 Code calls them: "codex,claudeAgent".
    pub ai: String,
    /// The piece of work this is a step of, or nothing.
    pub work: String,
    /// The entry was replaced or removed.
    pub gone: bool,
}

/// A piece of work: entries with one goal, gathered under a name. Phones get these like entries.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Work {
    pub seq: i64,
    pub id: String,
    pub name: String,
    /// One sentence on where it stands.
    pub now: String,
    pub project: String,
    /// One of `work::ICONS`.
    pub icon: String,
    /// When these words were written. Two computers can work on the same thing, and then the newest words count.
    pub at: i64,
    pub gone: bool,
}

/// A conversation between two pauses of 30 minutes or more.
#[derive(Clone, Debug)]
pub struct Stretch {
    pub key: String,
    pub source: String,
    pub conversation: String,
    /// File path or thread id where the messages can be read again, and how far into the file they begin.
    pub place: String,
    pub offset: i64,
    pub start: i64,
    pub last: i64,
    /// Where the newest entry of this stretch begins. It is written again when the conversation goes on.
    pub tail: i64,
}

/// How far one conversation file or thread has been looked through.
#[derive(Default, Clone, PartialEq)]
pub struct Place {
    pub size: i64,
    pub changed: i64,
    /// Time of its last message, and the stretch that message belongs to.
    pub last: i64,
    pub stretch: String,
}

pub struct Phone {
    pub name: String,
    pub seen: i64,
}

pub struct Store {
    db: Mutex<Connection>,
    changed: watch::Sender<u64>,
}

const SCHEMA: &str = "
pragma journal_mode = wal;
pragma synchronous = normal;
create table if not exists entry (
  id text primary key, seq integer not null unique, start integer not null, end integer not null, title text not null,
  summary text not null, project text not null, category text not null, source text not null, gone integer not null,
  ai text not null default '', work text not null default '');
create index if not exists entry_start on entry (start);
create table if not exists work (
  id text primary key, seq integer not null unique, name text not null, now text not null, project text not null,
  icon text not null, at integer not null, gone integer not null);
create table if not exists look (day integer primary key, seq integer not null, at integer not null);
create table if not exists stretch (
  key text primary key, source text not null, conversation text not null, place text not null,
  offset integer not null, start integer not null, last integer not null, done integer not null,
  tail integer not null, tried integer not null);
create table if not exists place (
  name text primary key, size integer not null, changed integer not null, last integer not null, stretch text not null);
create table if not exists phone (id text primary key, name text not null, seen integer not null);
create table if not exists note (key text primary key, value text not null);
";

fn entry(r: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get("id")?, seq: r.get("seq")?, start: r.get("start")?, end: r.get("end")?, title: r.get("title")?,
        summary: r.get("summary")?, project: r.get("project")?, category: r.get("category")?, source: r.get("source")?,
        ai: r.get("ai")?, work: r.get("work")?, gone: r.get("gone")?,
    })
}

fn work(r: &Row) -> rusqlite::Result<Work> {
    Ok(Work {
        id: r.get("id")?, seq: r.get("seq")?, name: r.get("name")?, now: r.get("now")?, project: r.get("project")?,
        icon: r.get("icon")?, at: r.get("at")?, gone: r.get("gone")?,
    })
}

fn rows<T>(db: &Connection, sql: &str, p: impl rusqlite::Params, read: impl Fn(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    Ok(db.prepare(sql)?.query_map(p, |r| read(r))?.collect::<Result<_, _>>()?)
}

/// Entries and pieces of work count their changes together.
fn newest(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("select max((select coalesce(max(seq), 0) from entry), (select coalesce(max(seq), 0) from work))", [], |r| r.get(0))
}

fn stretch(r: &Row) -> rusqlite::Result<Stretch> {
    Ok(Stretch {
        key: r.get("key")?, source: r.get("source")?, conversation: r.get("conversation")?, place: r.get("place")?,
        offset: r.get("offset")?, start: r.get("start")?, last: r.get("last")?, tail: r.get("tail")?,
    })
}

impl Store {
    pub fn open() -> Result<Self> {
        let db = Connection::open(crate::config::dir().join("strata.db"))?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db.execute_batch(SCHEMA)?;
        // The first versions noted neither which AI ran nor pieces of work.
        for column in ["ai", "work"] {
            if db.prepare(&format!("select {column} from entry")).is_err() {
                db.execute_batch(&format!("alter table entry add column {column} text not null default ''"))?;
            }
        }
        Ok(Self { db: Mutex::new(db), changed: watch::channel(0).0 })
    }

    /// Fires whenever something a phone shows has changed.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Removes the entries in `gone` and adds or replaces those in `new`, all at once. One that is replaced stays in its piece of work.
    pub fn put(&self, gone: &[String], new: &[Entry]) -> Result<()> {
        if gone.is_empty() && new.is_empty() {
            return Ok(());
        }
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let mut seq = newest(&tx)?;
        for id in gone.iter().filter(|id| !new.iter().any(|e| e.id == **id)) {
            seq += 1;
            tx.execute("update entry set gone = 1, title = '', summary = '', seq = ?2 where id = ?1", params![id, seq])?;
        }
        for e in new {
            seq += 1;
            tx.execute(
                "insert into entry (id, seq, start, end, title, summary, project, category, source, ai, gone)
                 values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0)
                 on conflict (id) do update set seq = excluded.seq, start = excluded.start, end = excluded.end, title = excluded.title,
                 summary = excluded.summary, project = excluded.project, category = excluded.category, source = excluded.source,
                 ai = excluded.ai, gone = 0",
                params![e.id, seq, e.start, e.end, e.title, e.summary, e.project, e.category, e.source, e.ai],
            )?;
        }
        tx.commit()?;
        drop(db);
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    fn entries(&self, sql: &str, p: impl rusqlite::Params) -> Result<Vec<Entry>> {
        rows(&self.db.lock().unwrap(), sql, p, entry)
    }

    /// Changes a phone has not seen yet, oldest first: the number of each change, and the line for the phone.
    pub fn after(&self, seq: i64) -> Result<Vec<(i64, Value)>> {
        let mut db = self.db.lock().unwrap();
        // Both lists have to come from the same moment, or a change made in between would never be sent.
        let tx = db.transaction()?;
        let entries = rows(&tx, "select * from entry where seq > ?1 order by seq limit 500", [seq], entry)?;
        let works = rows(&tx, "select * from work where seq > ?1 order by seq limit 500", [seq], work)?;
        let entries = entries.iter().map(|e| (e.seq, json!({"entry": e})));
        let mut all: Vec<_> = entries.chain(works.iter().map(|w| (w.seq, json!({"work": w})))).collect();
        all.sort_by_key(|c| c.0);
        all.truncate(500);
        Ok(all)
    }

    pub fn between(&self, from: i64, to: i64) -> Result<Vec<Entry>> {
        self.entries("select * from entry where gone = 0 and start >= ?1 and start < ?2 order by start", [from, to])
    }

    /// T3 Code entries that do not say yet which AI ran.
    pub fn without_ai(&self) -> Result<Vec<Entry>> {
        self.entries("select * from entry where gone = 0 and source = 'T3 Code' and ai = ''", [])
    }

    #[cfg(target_os = "macos")]
    pub fn last_screen_entry(&self) -> Result<Option<Entry>> {
        let sql = "select * from entry where gone = 0 and source = 'Screen' order by end desc limit 1";
        Ok(self.entries(sql, [])?.pop())
    }

    /// Entries of one stretch that begin at or after `from`.
    pub fn stretch_entries(&self, key: &str, from: i64) -> Result<Vec<String>> {
        let found = self.entries("select * from entry where gone = 0 and id glob ?1 || ':*' and start >= ?2", params![key, from])?;
        Ok(found.into_iter().map(|e| e.id).collect())
    }

    /// The project a conversation was about before a time, or nothing.
    pub fn project_before(&self, conversation: &str, time: i64) -> Result<String> {
        let sql = "select * from entry where gone = 0 and project != '' and id glob ?1 || ':*' and start < ?2 order by start desc limit 1";
        Ok(self.entries(sql, params![conversation, time])?.pop().map(|e| e.project).unwrap_or_default())
    }

    /// Project names already in use, so that new entries reuse them.
    pub fn projects(&self) -> Result<Vec<String>> {
        let sql = "select project from (select project, start from entry where gone = 0 union all select project, at from work where gone = 0)
                   where project != '' group by project order by max(start) desc limit 40";
        rows(&self.db.lock().unwrap(), sql, [], |r| r.get(0))
    }

    /// Grows whenever something new was done.
    pub fn newest_end(&self) -> Result<i64> {
        Ok(self.db.lock().unwrap().query_row("select coalesce(max(end), 0) from entry where gone = 0", [], |r| r.get(0))?)
    }

    /// When each entry began, and the number of its last change.
    pub fn starts(&self) -> Result<Vec<(i64, i64)>> {
        rows(&self.db.lock().unwrap(), "select start, seq from entry where gone = 0", [], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// Pieces of work with a step in this period, the last one worked on first.
    pub fn works(&self, from: i64, to: i64) -> Result<Vec<Work>> {
        let sql = "select w.* from work w join entry e on e.work = w.id where w.gone = 0 and e.gone = 0 and e.start >= ?1 and e.start < ?2
                   group by w.id order by max(e.end) desc";
        rows(&self.db.lock().unwrap(), sql, [from, to], work)
    }

    /// How many steps a piece of work has on other days than this one.
    pub fn steps_outside(&self, work: &str, day: (i64, i64)) -> Result<i64> {
        let sql = "select count(*) from entry where gone = 0 and work = ?1 and (start < ?2 or start >= ?3)";
        Ok(self.db.lock().unwrap().query_row(sql, params![work, day.0, day.1], |r| r.get(0))?)
    }

    /// For each day that was looked through, by when it begins: the last change seen then, and when that was.
    pub fn looks(&self) -> Result<HashMap<i64, (i64, i64)>> {
        let all = rows(&self.db.lock().unwrap(), "select day, seq, at from look", [], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        Ok(all.into_iter().collect())
    }

    /// Keeps what a look through one day brought: new words for pieces of work, and the entries that moved, each with its piece of work.
    /// `seen` is the last change of that day the look knew about.
    pub fn gather(&self, day: (i64, i64), seen: i64, works: &[Work], moved: &[(String, String)]) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let mut seq = newest(&tx)?;
        let newer: i64 = tx.query_row(
            "select count(*) from entry where gone = 0 and start >= ?1 and start < ?2 and seq > ?3", [day.0, day.1, seen], |r| r.get(0))?;
        for w in works {
            seq += 1;
            tx.execute(
                "insert or replace into work (id, seq, name, now, project, icon, at, gone) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                params![w.id, seq, w.name, w.now, w.project, w.icon, w.at],
            )?;
        }
        for (id, work) in moved {
            seq += 1;
            tx.execute("update entry set work = ?2, seq = ?3 where id = ?1 and gone = 0", params![id, work, seq])?;
        }
        let sql = "select id from work where gone = 0 and not exists (select 1 from entry e where e.work = work.id and e.gone = 0)";
        for id in rows(&tx, sql, [], |r| r.get::<_, String>(0))? {
            seq += 1;
            tx.execute("update work set gone = 1, name = '', now = '', seq = ?2 where id = ?1", params![id, seq])?;
        }
        // Something written while Luna was thinking still has to be looked at.
        let seq = if newer > 0 { seen } else { seq };
        tx.execute("insert or replace into look values (?1, ?2, ?3)", [day.0, seq, now()])?;
        tx.commit()?;
        drop(db);
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    /// Notes when a stretch last had a message. Known stretches keep their progress.
    pub fn saw_stretch(&self, s: &Stretch) -> Result<()> {
        self.db.lock().unwrap().execute(
            "insert into stretch (key, source, conversation, place, offset, start, last, done, tail, tried)
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?6, 0)
             on conflict (key) do update set last = excluded.last, place = excluded.place, offset = excluded.offset",
            params![s.key, s.source, s.conversation, s.place, s.offset, s.start, s.last],
        )?;
        Ok(())
    }

    pub fn stretch(&self, key: &str) -> Result<Option<Stretch>> {
        let db = self.db.lock().unwrap();
        Ok(db.query_row("select * from stretch where key = ?1", [key], stretch).optional()?)
    }

    pub fn place(&self, name: &str) -> Result<Place> {
        let db = self.db.lock().unwrap();
        let read = |r: &Row| Ok(Place { size: r.get("size")?, changed: r.get("changed")?, last: r.get("last")?, stretch: r.get("stretch")? });
        Ok(db.query_row("select * from place where name = ?1", [name], read).optional()?.unwrap_or_default())
    }

    pub fn set_place(&self, name: &str, p: &Place) -> Result<()> {
        let sql = "insert or replace into place values (?1, ?2, ?3, ?4, ?5)";
        self.db.lock().unwrap().execute(sql, params![name, p.size, p.changed, p.last, p.stretch])?;
        Ok(())
    }

    /// The newest stretch with unread messages. One still going on waits ten minutes between readings.
    pub fn next_stretch(&self) -> Result<Option<Stretch>> {
        let db = self.db.lock().unwrap();
        let sql = "select * from stretch where last > done and tried < ?1 and (last < ?2 or start < ?1) order by last desc limit 1";
        Ok(db.query_row(sql, [now() - 600, now() - 1800], stretch).optional()?)
    }

    /// Leaves a stretch alone until ten minutes after `time`.
    pub fn tried(&self, key: &str, time: i64) -> Result<()> {
        self.db.lock().unwrap().execute("update stretch set tried = ?2 where key = ?1", params![key, time])?;
        Ok(())
    }

    pub fn finished(&self, key: &str, done: i64, tail: i64) -> Result<()> {
        self.db.lock().unwrap().execute("update stretch set done = ?2, tail = ?3 where key = ?1", params![key, done, tail])?;
        Ok(())
    }

    /// Stretches still to be read that began in this period.
    pub fn waiting(&self, from: i64, to: i64) -> Result<i64> {
        let sql = "select count(*) from stretch where last > done and start >= ?1 and start < ?2";
        Ok(self.db.lock().unwrap().query_row(sql, [from, to], |r| r.get(0))?)
    }

    pub fn phones(&self) -> Result<Vec<Phone>> {
        let db = self.db.lock().unwrap();
        let rows = db.prepare("select * from phone order by name")?
            .query_map([], |r| Ok(Phone { name: r.get("name")?, seen: r.get("seen")? }))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn add_phone(&self, id: &str, name: &str) -> Result<()> {
        self.db.lock().unwrap().execute("insert or replace into phone values (?1, ?2, ?3)", params![id, name, now()])?;
        Ok(())
    }

    /// True when this phone is paired. Also notes that it was here.
    pub fn phone_seen(&self, id: &str) -> Result<bool> {
        Ok(self.db.lock().unwrap().execute("update phone set seen = ?2 where id = ?1", params![id, now()])? > 0)
    }

    pub fn forget_phone(&self, name: &str) -> Result<usize> {
        Ok(self.db.lock().unwrap().execute("delete from phone where name = ?1", [name])?)
    }

    pub fn note(&self, key: &str) -> Result<Option<String>> {
        let db = self.db.lock().unwrap();
        Ok(db.query_row("select value from note where key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_note(&self, key: &str, value: &str) -> Result<()> {
        if self.note(key)?.as_deref() == Some(value) {
            return Ok(());
        }
        self.db.lock().unwrap().execute("insert or replace into note values (?1, ?2)", [key, value])?;
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    /// Whether the person paused recording the screen. Kept until they resume it, also after a restart.
    pub fn paused(&self) -> bool {
        self.note("paused").ok().flatten().is_some_and(|p| p == "yes")
    }

    /// Takes a note away and returns it, so that it can be used only once.
    pub fn take_note(&self, key: &str) -> Result<Option<String>> {
        let db = self.db.lock().unwrap();
        Ok(db.query_row("delete from note where key = ?1 returning value", [key], |r| r.get(0)).optional()?)
    }
}

impl Store {
    /// Problems a person can do something about, in plain words.
    pub fn troubles(&self) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let sql = "select distinct value from note where key glob 'trouble *' and value != '' order by value";
        let rows = db.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(rows)
    }
}
