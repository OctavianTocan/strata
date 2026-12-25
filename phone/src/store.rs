//! Everything the app remembers. Computers send only what changed, so the timeline is all here and opens without a connection.

use anyhow::Result;
use rusqlite::{Connection, Params, Row as Found, params, types::ValueRef};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};
use rune::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// The project of work that the person took out of every project.
pub const NOWHERE: &str = "-";

/// Each step brings the file from one version to the next. The last version is the number of steps.
const STEPS: [&str; 6] = [
    "create table host (id text primary key, relay text not null, token text not null, name text not null, have integer not null, seen integer not null, status text not null);
     create table entry (host text not null, id text not null, start integer not null, end integer not null, title text not null, summary text not null, project text not null, category text not null, source text not null, primary key (host, id));
     create index entry_start on entry (start);
     create table self (key blob not null);",
    "alter table entry add column ai text not null default '';",
    "alter table entry add column work text not null default '';
     create table work (host text not null, id text not null, name text not null, now text not null, project text not null, icon text not null, at integer not null, primary key (host, id));
     create table label (project text primary key, name text not null, icon text not null, color integer not null, same text not null);
     create table wish (text text not null, at integer not null);",
    "alter table entry add column step text not null default '';
     alter table label add column pinned integer not null default 0;
     alter table label add column hidden integer not null default 0;
     create table project (host text not null, id text not null, name text not null, icon text not null, about text not null, at integer not null, primary key (host, id));
     create table place (work text primary key, project text not null, same text not null);
     create table wanted (id text primary key, about text not null);",
    // An app without this table skipped the tasks, so the computers send everything once more.
    "create table task (host text not null, id text not null, text text not null, state text not null, asked integer not null, at integer not null, primary key (host, id));
     update host set have = 0;",
    "alter table host add column at text not null default '';",
];

/// One recording.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub host: String,
    pub id: String,
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub summary: String,
    pub project: String,
    pub category: String,
    pub source: String,
    pub ai: String,
    pub work: String,
    pub step: String,
}

impl Entry {
    /// Two computers can use the same id.
    pub fn key(&self) -> String {
        format!("{}{}", self.host, self.id)
    }
}

/// Something that the person asked an agent for.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub host: String,
    pub id: String,
    pub text: String,
    /// `open`, `done` or `dropped`.
    pub state: String,
    pub asked: i64,
    /// When the state became what it is.
    pub at: i64,
}

impl Task {
    pub fn done(&self) -> bool {
        self.state == "done"
    }

    pub fn open(&self) -> bool {
        self.state == "open"
    }

    /// The conversation that it comes from, as [`Entry::chat`] calls it.
    pub fn chat(&self) -> &str {
        self.id.rsplit_once(':').map_or("", |(chat, _)| chat)
    }
}

/// What a computer calls a piece of work.
#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub host: String,
    pub id: String,
    pub name: String,
    pub now: String,
    pub project: String,
    pub icon: String,
}

/// What a computer calls a project.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub host: String,
    pub id: String,
    pub name: String,
    pub icon: String,
    pub about: String,
}

/// What the person changed about a project or a computer. Empty means: as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub project: String,
    pub name: String,
    pub icon: String,
    pub color: i32,
    pub same: String,
    pub pinned: bool,
    pub hidden: bool,
}

impl Label {
    pub fn new(project: &str) -> Self {
        Self { project: project.into(), name: String::new(), icon: String::new(), color: -1, same: String::new(), pinned: false, hidden: false }
    }
}

/// Where the person put a piece of work: into another project, into [`NOWHERE`], or together with the same one.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub work: String,
    pub project: String,
    pub same: String,
}

/// A project that the person asked for in their own words. A computer finds a name for it, and what belongs to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: String,
    pub about: String,
}

/// What the person wants every title and summary to follow.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub text: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Step {
    pub title: String,
    pub why: String,
    pub project: String,
}

/// A paired computer, with the last thing it said about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Host {
    pub id: String,
    /// Where it was the last time, so that the first call can go there.
    pub at: Vec<std::net::SocketAddr>,
    pub relay: String,
    pub token: String,
    pub name: String,
    pub have: i64,
    pub seen: i64,
    pub trouble: Vec<String>,
    pub next: Vec<Step>,
    /// None: a computer with an older version of Strata, which can't be told anything.
    pub wish: Option<Wish>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Said {
    trouble: Vec<String>,
    next: Vec<Step>,
    words: Option<Wish>,
}

/// One line from a computer.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Line {
    status: Option<Value>,
    entry: Option<Row>,
    work: Option<Row>,
    project: Option<Row>,
    task: Option<Row>,
}

impl Line {
    /// Whether it says that chats can be opened on this computer.
    pub fn chats(&self) -> bool {
        self.status.as_ref().is_some_and(|status| status["chats"] == true)
    }

    /// Whether it says that this computer can list what was asked for in a chat.
    pub fn tasks(&self) -> bool {
        self.status.as_ref().is_some_and(|status| status["tasks"] == true)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Row {
    id: String,
    seq: i64,
    gone: bool,
    start: i64,
    end: i64,
    title: String,
    summary: String,
    project: String,
    category: String,
    source: String,
    ai: String,
    work: String,
    step: String,
    name: String,
    now: String,
    icon: String,
    about: String,
    text: String,
    state: String,
    asked: i64,
    at: i64,
}

/// All that the screens are made of.
pub struct All {
    pub entries: Vec<Entry>,
    pub tasks: Vec<Task>,
    pub works: Vec<Work>,
    pub told: Vec<Told>,
    pub labels: Vec<Label>,
    pub places: Vec<Place>,
    pub wanted: Vec<Wanted>,
}

pub struct Store {
    db: Mutex<Connection>,
    /// Tells whenever something on the screen may have changed.
    pub changes: watch::Sender<()>,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64)
}

/// A text without the marks that programmers put around code.
fn plain(text: &str) -> String {
    text.replace('`', "")
}

fn list<T>(db: &Connection, sql: &str, with: impl Params, row: impl FnMut(&Found) -> rusqlite::Result<T>) -> rusqlite::Result<Vec<T>> {
    let mut asked = db.prepare_cached(sql)?;
    let all = asked.query_map(with, row)?.collect();
    all
}

/// Rows as the computers read them.
fn table(db: &Connection, sql: &str, with: impl Params) -> rusqlite::Result<Vec<Value>> {
    list(db, sql, with, |row| {
        let mut all = Map::new();
        for (i, name) in row.as_ref().column_names().into_iter().enumerate() {
            let value = match row.get_ref(i)? {
                ValueRef::Integer(number) => number.into(),
                ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
                _ => Value::Null,
            };
            all.insert(name.into(), value);
        }
        Ok(Value::Object(all))
    })
}

impl Store {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: &Path) -> Result<Self> {
        Self::with(Connection::open(path)?)
    }

    /// A record in memory, filled with a copy of an earlier one.
    #[cfg(target_arch = "wasm32")]
    pub fn copied(earlier: Option<&[u8]>) -> Result<Self> {
        let mut db = Connection::open_in_memory()?;
        if let Some(earlier) = earlier {
            db.deserialize_read_exact("main", earlier, earlier.len(), false)?;
        }
        Self::with(db)
    }

    /// The whole record as one file.
    #[cfg(target_arch = "wasm32")]
    pub fn copy(&self) -> Result<Vec<u8>> {
        Ok(self.db().serialize("main")?.to_vec())
    }

    fn with(mut db: Connection) -> Result<Self> {
        let from = db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))? as usize;
        if from < STEPS.len() {
            let all = db.transaction()?;
            for step in &STEPS[from..] {
                all.execute_batch(step)?;
            }
            // The computers may have sent something new to the app before it could keep it, so they send everything again.
            all.execute("update host set have = 0", [])?;
            all.pragma_update(None, "user_version", STEPS.len() as i64)?;
            all.commit()?;
        }
        Ok(Self { db: Mutex::new(db), changes: watch::Sender::new(()) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes several things, all or none.
    fn change(&self, act: impl FnOnce(&Connection) -> rusqlite::Result<()>) -> Result<()> {
        let mut db = self.db();
        let all = db.transaction()?;
        act(&all)?;
        all.commit()?;
        drop(db);
        self.changes.send_replace(());
        Ok(())
    }

    /// This phone's own key. Computers know the phone by it.
    pub fn key(&self) -> Result<[u8; 32]> {
        let db = self.db();
        if let Some(key) = list(&db, "select key from self", [], |row| row.get(0))?.pop() {
            return Ok(key);
        }
        let key = iroh::SecretKey::generate().to_bytes();
        db.execute("insert into self values (?)", [key])?;
        Ok(key)
    }

    pub fn hosts(&self) -> Result<Vec<Host>> {
        Ok(list(&self.db(), "select id, relay, token, name, have, seen, status, at from host order by name", [], |row| {
            let said: Said = serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or_default();
            let next = said.next.into_iter().map(|step| Step { title: plain(&step.title), why: plain(&step.why), ..step }).collect();
            Ok(Host {
                id: row.get(0)?,
                at: serde_json::from_str(&row.get::<_, String>(7)?).unwrap_or_default(),
                relay: row.get(1)?,
                token: row.get(2)?,
                name: row.get(3)?,
                have: row.get(4)?,
                seen: row.get(5)?,
                trouble: said.trouble,
                next,
                wish: said.words,
            })
        })?)
    }

    pub fn all(&self) -> Result<All> {
        let db = self.db();
        Ok(All {
            // From the newest to the oldest.
            entries: list(&db, "select host, id, start, end, title, summary, project, category, source, ai, work, step from entry order by start desc, end", [], |r| {
                Ok(Entry {
                    host: r.get(0)?,
                    id: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                    title: r.get(4)?,
                    summary: r.get(5)?,
                    project: r.get(6)?,
                    category: r.get(7)?,
                    source: r.get(8)?,
                    ai: r.get(9)?,
                    work: r.get(10)?,
                    step: r.get(11)?,
                })
            })?,
            tasks: list(&db, "select host, id, text, state, asked, at from task order by asked, rowid", [], |r| {
                Ok(Task { host: r.get(0)?, id: r.get(1)?, text: r.get(2)?, state: r.get(3)?, asked: r.get(4)?, at: r.get(5)? })
            })?,
            // Two computers can know the same piece of work.
            works: list(&db, "select host, id, name, now, project, icon from work", [], |r| {
                Ok(Work { host: r.get(0)?, id: r.get(1)?, name: r.get(2)?, now: r.get(3)?, project: r.get(4)?, icon: r.get(5)? })
            })?,
            told: list(&db, "select host, id, name, icon, about from project", [], |r| {
                Ok(Told { host: r.get(0)?, id: r.get(1)?, name: r.get(2)?, icon: r.get(3)?, about: r.get(4)? })
            })?,
            labels: list(&db, "select project, name, icon, color, same, pinned, hidden from label", [], |r| {
                Ok(Label { project: r.get(0)?, name: r.get(1)?, icon: r.get(2)?, color: r.get(3)?, same: r.get(4)?, pinned: r.get(5)?, hidden: r.get(6)? })
            })?,
            places: list(&db, "select work, project, same from place", [], |r| Ok(Place { work: r.get(0)?, project: r.get(1)?, same: r.get(2)? }))?,
            wanted: list(&db, "select id, about from wanted order by rowid desc", [], |r| Ok(Wanted { id: r.get(0)?, about: r.get(1)? }))?,
        })
    }

    pub fn label(&self, labels: &[Label]) -> Result<()> {
        self.change(|db| {
            for l in labels {
                db.execute("insert or replace into label values (?, ?, ?, ?, ?, ?, ?)", params![l.project, l.name, l.icon, l.color, l.same, l.pinned, l.hidden])?;
            }
            Ok(())
        })
    }

    pub fn place(&self, places: &[Place]) -> Result<()> {
        self.change(|db| {
            for p in places {
                db.execute("insert or replace into place values (?, ?, ?)", params![p.work, p.project, p.same])?;
            }
            Ok(())
        })
    }

    /// Asks the computers for a project.
    pub fn want(&self, wanted: &Wanted) -> Result<()> {
        self.change(|db| db.execute("insert into wanted values (?, ?)", params![wanted.id, wanted.about]).map(drop))
    }

    pub fn wanted(&self) -> Result<Vec<Wanted>> {
        Ok(list(&self.db(), "select id, about from wanted order by rowid desc", [], |r| Ok(Wanted { id: r.get(0)?, about: r.get(1)? }))?)
    }

    pub fn drop_wanted(&self, id: &str) -> Result<()> {
        self.change(|db| db.execute("delete from wanted where id = ?", [id]).map(drop))
    }

    /// The newest wish, wherever the person wrote it: with two phones, the computers bring it from one to the other.
    pub fn wish(&self) -> Result<Option<Wish>> {
        let mut all: Vec<Wish> = self.hosts()?.into_iter().filter_map(|host| host.wish).collect();
        all.extend(list(&self.db(), "select text, at from wish", [], |r| Ok(Wish { text: r.get(0)?, at: r.get(1)? }))?);
        Ok(all.into_iter().max_by_key(|wish| wish.at))
    }

    pub fn set_wish(&self, text: &str) -> Result<()> {
        self.change(|db| {
            db.execute("delete from wish", [])?;
            db.execute("insert into wish values (?, ?)", params![text, now()]).map(drop)
        })
    }

    /// What the phone tells a computer: what the person wishes for, and what is going on at the other computers. Those know each other's projects by name.
    pub fn news(&self, host: &str) -> Result<Map<String, Value>> {
        let mut news = Map::new();
        if let Some(wish) = self.wish()? {
            news.insert("words".into(), json!({ "text": wish.text, "at": wish.at }));
        }
        let db = self.db();
        let wanted = table(&db, "select id, about from wanted", [])?;
        let projects = table(&db, "select id, name, icon, about, at from project where host <> ? and name <> '' order by at desc limit 40", [host])?;
        let work = table(
            &db,
            "select w.id as id, w.name as name, w.now as now, coalesce(p.name, w.project) as project, w.at as at
             from work w left join project p on p.host = w.host and p.id = w.project
             where w.host <> ? and exists (select 1 from entry e where e.host = w.host and e.work = w.id and e.end > ?) order by w.at desc limit 40",
            params![host, now() - 7 * 86400],
        )?;
        for (key, rows) in [("wanted", wanted), ("projects", projects), ("work", work)] {
            if !rows.is_empty() {
                news.insert(key.into(), rows.into());
            }
        }
        Ok(news)
    }

    pub fn add(&self, host: &Host) -> Result<()> {
        self.change(|db| {
            db.execute(
                "insert into host values (?, ?, ?, ?, 0, 0, '', ?) on conflict (id) do update set relay = excluded.relay, token = excluded.token, name = excluded.name, at = excluded.at",
                params![host.id, host.relay, host.token, host.name, serde_json::to_string(&host.at).unwrap_or_default()],
            )
            .map(drop)
        })
    }

    pub fn forget(&self, host: &str) -> Result<()> {
        self.change(|db| {
            for table in ["entry", "work", "project", "task"] {
                db.execute(&format!("delete from {table} where host = ?"), [host])?;
            }
            db.execute("delete from host where id = ?", [host]).map(drop)
        })
    }

    pub fn have(&self, host: &str) -> Result<i64> {
        Ok(self.db().query_row("select have from host where id = ?", [host], |row| row.get(0))?)
    }

    pub fn seen(&self, host: &str) -> Result<()> {
        self.db().execute("update host set seen = ? where id = ?", params![now(), host])?;
        Ok(())
    }

    /// Saves lines from a computer, all or none, so that nothing is skipped when the connection ends halfway.
    pub fn take(&self, host: &str, lines: &[Line]) -> Result<()> {
        self.change(|db| {
            // A computer that this phone just forgot may still be sending.
            if list(db, "select 1 from host where id = ?", [host], |_| Ok(()))?.is_empty() {
                return Ok(());
            }
            for line in lines {
                if let Some(status) = &line.status {
                    let name = status["name"].as_str().unwrap_or_default();
                    db.execute("update host set status = ?1, name = ?2 where id = ?3", params![status.to_string(), name, host])?;
                    if status["at"].is_array() {
                        db.execute("update host set at = ?1 where id = ?2", params![status["at"].to_string(), host])?;
                    }
                }
                let rows = [("entry", &line.entry), ("work", &line.work), ("project", &line.project), ("task", &line.task)];
                let Some((table, row)) = rows.into_iter().find_map(|(table, row)| Some((table, row.as_ref()?))) else { continue };
                match table {
                    _ if row.gone => db.execute(&format!("delete from {table} where host = ? and id = ?"), [host, &row.id])?,
                    "work" => db.execute(
                        "insert or replace into work values (?, ?, ?, ?, ?, ?, ?)",
                        params![host, row.id, row.name, plain(&row.now), row.project, row.icon, row.at],
                    )?,
                    "project" => {
                        db.execute("insert or replace into project values (?, ?, ?, ?, ?, ?)", params![host, row.id, row.name, row.icon, row.about, row.at])?
                    }
                    "task" => db.execute(
                        "insert into task values (?, ?, ?, ?, ?, ?) on conflict (host, id) do update set text = excluded.text, state = excluded.state, asked = excluded.asked, at = excluded.at",
                        params![host, row.id, plain(&row.text), row.state, row.asked, row.at],
                    )?,
                    _ => db
                        .prepare_cached(
                            "insert or replace into entry (host, id, start, end, title, summary, project, category, source, ai, work, step)
                             values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                        )?
                        .execute(params![
                            host,
                            row.id,
                            row.start,
                            row.end,
                            plain(&row.title),
                            plain(&row.summary),
                            row.project,
                            row.category,
                            row.source,
                            row.ai,
                            row.work,
                            row.step
                        ])?,
                };
                db.execute("update host set have = max(have, ?) where id = ?", params![row.seq, host])?;
            }
            db.execute("update host set seen = ? where id = ?", params![now(), host]).map(drop)
        })
    }
}
