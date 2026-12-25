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
    /// The piece of work this belongs to, or nothing.
    pub work: String,
    /// The step of that work it was a part of. Entries of one day with the same step are one step.
    pub step: String,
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
    /// The id of its project, or nothing.
    pub project: String,
    /// When these words were written. Two computers can work on the same thing, and then the newest words count.
    pub at: i64,
    pub gone: bool,
}

/// Something the person keeps coming back to. Phones get these like entries.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Project {
    pub seq: i64,
    pub id: String,
    pub name: String,
    /// One of `work::ICONS`.
    pub icon: String,
    /// One line on what belongs here.
    pub about: String,
    pub at: i64,
    pub gone: bool,
}

/// Something the person asked an agent for in a conversation. Phones get these like entries.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Task {
    pub seq: i64,
    /// The conversation it was asked for in, and a number of its own there.
    pub id: String,
    pub text: String,
    /// One of `STATES`.
    pub state: String,
    /// When the person asked for it, and when that last changed.
    pub asked: i64,
    pub at: i64,
    pub gone: bool,
}

pub const STATES: [&str; 3] = ["open", "done", "dropped"];

impl Task {
    pub fn number(&self) -> i64 {
        self.id.rsplit(':').next().and_then(|n| n.parse().ok()).unwrap_or(0)
    }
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
  ai text not null default '', work text not null default '', step text not null default '');
create index if not exists entry_start on entry (start);
create table if not exists work (
  id text primary key, seq integer not null unique, name text not null, now text not null, project text not null,
  at integer not null, gone integer not null);
create table if not exists project (
  id text primary key, seq integer not null unique, name text not null, icon text not null, about text not null,
  at integer not null, gone integer not null);
create table if not exists task (
  id text primary key, seq integer not null unique, text text not null, state text not null, asked integer not null,
  at integer not null, gone integer not null);
create table if not exists listed (conversation text primary key, upto integer not null);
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
        ai: r.get("ai")?, work: r.get("work")?, step: r.get("step")?, gone: r.get("gone")?,
    })
}

fn work(r: &Row) -> rusqlite::Result<Work> {
    Ok(Work {
        id: r.get("id")?, seq: r.get("seq")?, name: r.get("name")?, now: r.get("now")?, project: r.get("project")?,
        at: r.get("at")?, gone: r.get("gone")?,
    })
}

fn project(r: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get("id")?, seq: r.get("seq")?, name: r.get("name")?, icon: r.get("icon")?, about: r.get("about")?,
        at: r.get("at")?, gone: r.get("gone")?,
    })
}

fn task(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get("id")?, seq: r.get("seq")?, text: r.get("text")?, state: r.get("state")?, asked: r.get("asked")?,
        at: r.get("at")?, gone: r.get("gone")?,
    })
}

fn rows<T>(db: &Connection, sql: &str, p: impl rusqlite::Params, read: impl Fn(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    Ok(db.prepare(sql)?.query_map(p, |r| read(r))?.collect::<Result<_, _>>()?)
}

/// Entries, pieces of work, projects and tasks count their changes together.
fn newest(db: &Connection) -> rusqlite::Result<i64> {
    let sql = "select max(n) from (select max(seq) n from entry union all select max(seq) from work
               union all select max(seq) from project union all select max(seq) from task)";
    db.query_row(sql, [], |r| Ok(r.get::<_, Option<i64>>(0)?.unwrap_or(0)))
}

/// Writes projects down, and returns the number of the last change.
fn keep(db: &Connection, projects: &[Project]) -> rusqlite::Result<i64> {
    let mut seq = newest(db)?;
    for p in projects {
        seq += 1;
        db.execute(
            "insert or replace into project (id, seq, name, icon, about, at, gone) values (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![p.id, seq, p.name, p.icon, p.about, p.at, p.gone],
        )?;
    }
    Ok(seq)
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
        for column in ["ai", "work", "step"] {
            if db.prepare(&format!("select {column} from entry")).is_err() {
                db.execute_batch(&format!("alter table entry add column {column} text not null default ''"))?;
            }
        }
        // Pieces of work once had no projects of their own. Everything is read again then.
        if db.prepare("select icon from work").is_ok() {
            let last = newest(&db)?;
            db.execute_batch(&format!("begin; drop table work; delete from look; update entry set work = '', seq = seq + {last}; commit"))?;
            db.execute_batch(SCHEMA)?;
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
        // All lists have to come from the same moment, or a change made in between would never be sent.
        let tx = db.transaction()?;
        let entries = rows(&tx, "select * from entry where seq > ?1 order by seq limit 500", [seq], entry)?;
        let works = rows(&tx, "select * from work where seq > ?1 order by seq limit 500", [seq], work)?;
        let projects = rows(&tx, "select * from project where seq > ?1 order by seq limit 500", [seq], project)?;
        let tasks = rows(&tx, "select * from task where seq > ?1 order by seq limit 500", [seq], task)?;
        let mut all: Vec<_> = entries.iter().map(|e| (e.seq, json!({"entry": e}))).collect();
        all.extend(works.iter().map(|w| (w.seq, json!({"work": w}))));
        all.extend(projects.iter().map(|p| (p.seq, json!({"project": p}))));
        all.extend(tasks.iter().map(|t| (t.seq, json!({"task": t}))));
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

    /// The person's projects, the last one worked on first.
    pub fn projects(&self) -> Result<Vec<Project>> {
        let sql = "select p.* from project p left join work w on w.project = p.id and w.gone = 0 left join entry e on e.work = w.id and e.gone = 0
                   where p.gone = 0 group by p.id order by coalesce(max(e.end), p.at) desc";
        rows(&self.db.lock().unwrap(), sql, [], project)
    }

    /// Which project each piece of work is part of, and what it is called, oldest first.
    pub fn filed(&self) -> Result<Vec<(String, String)>> {
        let sql = "select w.project, w.name from work w join entry e on e.work = w.id and e.gone = 0
                   where w.gone = 0 and w.project != '' group by w.id order by max(e.end)";
        rows(&self.db.lock().unwrap(), sql, [], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// The folders the work of each project happened in, the most common first.
    pub fn folders(&self) -> Result<HashMap<String, Vec<String>>> {
        let sql = "select w.project, e.project from entry e join work w on w.id = e.work
                   where e.gone = 0 and w.project != '' and e.project != '' group by 1, 2 order by count(*) desc";
        let mut folders: HashMap<String, Vec<String>> = HashMap::new();
        for (project, folder) in rows(&self.db.lock().unwrap(), sql, [], |r| Ok((r.get(0)?, r.get(1)?)))? {
            folders.entry(project).or_default().push(folder);
        }
        Ok(folders)
    }

    /// Pieces of work that are part of no project yet, the last one first, each with its folder and first steps, and the number of its last change.
    pub fn loose(&self) -> Result<Vec<(String, String, i64)>> {
        let sql = "select w.id, w.name || ' ['
                     || (select project from entry where work = w.id and gone = 0 group by project order by count(*) desc limit 1) || ']: '
                     || (select group_concat(step, ', ') from (select step from entry where work = w.id and gone = 0 group by step order by min(start) limit 4)), w.seq
                   from work w join entry e on e.work = w.id and e.gone = 0 where w.gone = 0 and w.project = '' group by w.id order by max(e.end) desc limit 400";
        rows(&self.db.lock().unwrap(), sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
    }

    /// Notes a project that the person asked for in their own words. It gets its name with the next look from far away.
    pub fn ask_for(&self, id: &str, about: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        let known: bool = db.query_row("select exists (select 1 from project where id = ?1)", [id], |r| r.get(0))?;
        if !known {
            keep(&db, &[Project { id: id.into(), about: about.into(), at: now(), ..Project::default() }])?;
        }
        Ok(())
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

    /// Pieces of work from before this time that sound like these entries, the closest first. Rare words weigh most.
    pub fn alike(&self, entries: &[Entry], before: i64) -> Result<Vec<Work>> {
        let db = self.db.lock().unwrap();
        db.execute_batch("drop table if exists temp.said; create virtual table temp.said using fts5(work unindexed, words)")?;
        let sql = "insert into temp.said select work, title || ' ' || summary from entry where gone = 0 and work != '' and start < ?1";
        db.execute(sql, [before])?;
        let mut close: HashMap<String, f64> = HashMap::new();
        for e in entries {
            let words: Vec<_> = e.title.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(|w| format!("\"{w}\"")).collect();
            let sql = "select work, -rank from temp.said where said match ?1 order by rank limit 5";
            for (work, score) in rows(&db, sql, [words.join(" OR ")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))? {
                let best = close.entry(work).or_default();
                *best = best.max(score);
            }
        }
        let mut close: Vec<_> = close.into_iter().collect();
        close.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut found = Vec::new();
        for (id, _) in close {
            found.extend(db.query_row("select * from work where id = ?1 and gone = 0", [id], work).optional()?);
        }
        Ok(found)
    }

    /// When a piece of work began.
    pub fn began(&self, work: &str) -> Result<Option<i64>> {
        Ok(self.db.lock().unwrap().query_row("select min(start) from entry where gone = 0 and work = ?1", [work], |r| r.get(0))?)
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

    /// Keeps what a look through one day brought: new projects, new words for pieces of work, and the entries that moved.
    /// `seen` is the last change of that day the look knew about.
    pub fn gather(&self, day: (i64, i64), seen: i64, projects: &[Project], works: &[Work], moved: &[Entry]) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let mut seq = keep(&tx, projects)?;
        let newer: i64 = tx.query_row(
            "select count(*) from entry where gone = 0 and start >= ?1 and start < ?2 and seq > ?3", [day.0, day.1, seen], |r| r.get(0))?;
        for w in works {
            seq += 1;
            tx.execute(
                "insert or replace into work (id, seq, name, now, project, at, gone) values (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                params![w.id, seq, w.name, w.now, w.project, w.at],
            )?;
        }
        for e in moved {
            seq += 1;
            tx.execute("update entry set work = ?2, step = ?3, seq = ?4 where id = ?1 and gone = 0", params![e.id, e.work, e.step, seq])?;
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

    /// Keeps what the look from far away brought. The work of a project that was joined to another one moves along, and so do
    /// the pieces of work that found their project.
    pub fn sort(&self, projects: &[Project], joined: &[(String, String)], placed: &[(String, String)]) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let mut seq = keep(&tx, projects)?;
        let mut moves = Vec::new();
        for (from, to) in joined {
            let works = rows(&tx, "select id from work where gone = 0 and project = ?1", [from], |r| r.get::<_, String>(0))?;
            moves.extend(works.into_iter().map(|id| (id, to)));
        }
        for (id, to) in moves.into_iter().chain(placed.iter().map(|(id, to)| (id.clone(), to))) {
            seq += 1;
            tx.execute("update work set project = ?2, seq = ?3 where id = ?1", params![id, to, seq])?;
        }
        tx.execute("insert or replace into look values (0, ?1, ?2)", [seq, now()])?;
        tx.commit()?;
        drop(db);
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    /// Keeps better names and descriptions of projects, which follow this version of the rules.
    pub fn name(&self, projects: &[Project], rules: i64) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        keep(&tx, projects)?;
        tx.execute("insert or replace into look values (-1, ?1, ?2)", [rules, now()])?;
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

    /// Everything that is noted of one conversation, oldest first, each part from its first message on.
    pub fn stretches(&self, conversation: &str) -> Result<Vec<Stretch>> {
        let sql = "select * from stretch where source || ':' || conversation = ?1 order by start";
        let found = rows(&self.db.lock().unwrap(), sql, [conversation], stretch)?;
        Ok(found.into_iter().map(|s| Stretch { tail: s.start, ..s }).collect())
    }

    /// What the person asked for in a conversation so far, oldest first.
    pub fn tasks(&self, conversation: &str) -> Result<Vec<Task>> {
        let sql = "select * from task where gone = 0 and id glob ?1 || ':*' order by asked, id";
        rows(&self.db.lock().unwrap(), sql, [conversation], task)
    }

    /// Whether the tasks of a conversation have been read at least once.
    pub fn listed(&self, conversation: &str) -> Result<bool> {
        let sql = "select 1 from listed where conversation = ?1 and upto >= 0";
        Ok(self.db.lock().unwrap().query_row(sql, [conversation], |_| Ok(())).optional()?.is_some())
    }

    /// Notes that a phone would like to see the tasks of an old conversation.
    pub fn wish(&self, conversation: &str) -> Result<()> {
        self.db.lock().unwrap().execute("insert or ignore into listed (conversation, upto) values (?1, -1)", [conversation])?;
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    /// Writes down tasks that are new or have changed, and that a conversation has been read up to a time.
    pub fn list(&self, conversation: &str, upto: i64, tasks: &[Task]) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let mut seq = newest(&tx)?;
        for t in tasks {
            seq += 1;
            tx.execute(
                "insert or replace into task (id, seq, text, state, asked, at, gone) values (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![t.id, seq, t.text, t.state, t.asked, t.at, t.gone],
            )?;
        }
        tx.execute("insert or replace into listed (conversation, upto) values (?1, ?2)", params![conversation, upto])?;
        tx.commit()?;
        drop(db);
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    /// The next conversation whose tasks have never been read: one a phone would like to see, or the last one since a time.
    pub fn unlisted(&self, since: i64) -> Result<Option<String>> {
        let db = self.db.lock().unwrap();
        let wish = db.query_row("select conversation from listed where upto < 0 limit 1", [], |r| r.get(0)).optional()?;
        if wish.is_some() {
            return Ok(wish);
        }
        let sql = "select s.source || ':' || s.conversation from stretch s join entry e on e.gone = 0 and e.id glob s.key || ':*'
                   where s.last > ?1 and s.done >= s.last and s.source in ('T3 Code', 'Codex', 'Claude') and s.source || ':' || s.conversation not in (select conversation from listed)
                   order by s.last desc limit 1";
        Ok(db.query_row(sql, [since], |r| r.get(0)).optional()?)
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

    pub fn phone_ids(&self) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let ids = db.prepare("select id from phone")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(ids)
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

    /// Counts a question to ChatGPT. Nobody has to hear about it, so this wakes nothing.
    pub fn asked(&self, tokens: i64) -> Result<()> {
        let today = now() / 86400;
        let mut days = self.questions()?;
        days.retain(|day| day.0 > today - 7);
        match days.last_mut() {
            Some(day) if day.0 == today => *day = (today, day.1 + 1, day.2 + tokens),
            _ => days.push((today, 1, tokens)),
        }
        self.db.lock().unwrap().execute("insert or replace into note values ('asked', ?1)", [serde_json::to_string(&days)?])?;
        Ok(())
    }

    /// The last seven days with questions to ChatGPT: the day, how many, and their tokens.
    pub fn questions(&self) -> Result<Vec<(i64, i64, i64)>> {
        Ok(self.note("asked")?.and_then(|days| serde_json::from_str(&days).ok()).unwrap_or_default())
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
