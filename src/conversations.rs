//! Turns conversations with coding agents into timeline entries.
//!
//! Every five minutes, files and threads that changed are looked through for new messages. Messages without a pause of
//! 30 minutes between them form a stretch. Luna then splits each stretch into entries, one per goal, newest stretch first.
use crate::{chatgpt::Trouble, config::{self, Config}, model, redact::redact, sources, store::{Entry, Place, STATES, Store, Stretch, Task, now}};
use anyhow::{Context, Result};
use chrono::{DateTime, Local, SecondsFormat};
use regex::{Captures, Regex};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::{Duration, UNIX_EPOCH},
};

const PAUSE: i64 = 30 * 60;
/// Conversations of the last week get a list of tasks by themselves.
const LISTED: i64 = 7 * 86400;
/// About 30,000 tokens. Longer stretches are read in several parts.
const PART: usize = 120_000;

const PROMPT: &str = "\
You turn one stretch of a person's conversation with a coding agent into timeline entries about the person's work.
Make a new entry only when the person moves to a different goal. Fixing, checking and discussing the same goal stay in one entry. Most stretches need one entry; long ones usually need two to five.
Return an empty list when there is nothing worth remembering, such as a greeting, a test message or a lone command.
Work through the text from the first line to the last. Every request the person made belongs to an entry, including the first one, and together the entries must cover the whole stretch.
Messages are numbered. \"from\" is the number of an entry's first message and \"to\" the number of its last one.
Answer only with JSON: {\"entries\":[{\"from\":1,\"to\":9,\"title\":\"up to 8 words\",\"summary\":\"one to three short sentences\",\"project\":\"\",\"category\":\"\"}]}";

/// For what comes from other apps, where the person talks with people.
const OTHERS: &str = "\
This time there is no coding agent. The text comes from {app}: messages, mail, a meeting or an event with other people. Lines of \"Person\" are the person's own, lines of \"Other\" begin with the name of who said it.
Write what it was about, what was agreed and what the person has to do now, with the names of the people. A meeting or an event is one entry. Small talk that leads to nothing needs no entry.
Leave the project empty unless the text clearly belongs to one of the projects.";

/// Asked together with the entries, so that a list of tasks costs no question of its own.
const TASKS: &str = "\
Keep a list of what the person asked the agent for. Each thing asked for is one task: a change, an answer, a check, a file. A message with five wishes gives five tasks.
Not a task: a greeting, thanks, \"continue\", agreeing to something that is already on the list, or something only the agent thought of.
Write a task in 3 to 9 words that begin with a verb, in the person's language and plain enough for someone who was not there. Leave out who asked.
\"state\" is \"done\" when the messages show that it is finished or answered, \"dropped\" when the person took it back or wants something else instead, and otherwise \"open\". When in doubt it is open. A task goes back to open when the person says it is not right yet.
The list so far comes with its numbers. Answer only with what is new or has changed: {\"n\":4,\"state\":\"done\",\"by\":31} for a task on the list, {\"text\":\"\",\"asked\":12,\"state\":\"open\"} for a new one. \"asked\" is the number of the message that asks for it, \"by\" the number of the message that shows the new state. Add \"text\" to a task on the list only when the person changed what they want. Never add a task twice.
";

struct Message {
    time: i64,
    person: bool,
    text: String,
}

pub async fn watch(store: Arc<Store>, config: Arc<Config>) -> Result<()> {
    loop {
        if config.conversations.is_empty() && !sources::folder().exists() {
            tokio::time::sleep(Duration::from_secs(300)).await;
            continue;
        }
        let looked = {
            let (store, config) = (store.clone(), config.clone());
            tokio::task::spawn_blocking(move || look(&store, &config)).await?
        };
        model::report(&store, "conversations", &looked);
        let next_look = now() + 300;
        while now() < next_look {
            let Some(stretch) = store.next_stretch()? else {
                // With nothing new to read, the latest conversations get their lists of tasks.
                let mut changes = store.changes();
                let Some(conversation) = store.unlisted(now() - LISTED)? else {
                    let _ = tokio::time::timeout(Duration::from_secs(30), changes.changed()).await;
                    continue;
                };
                let listed = list(&store, &config, &conversation).await;
                model::report(&store, "tasks", &listed);
                tokio::time::sleep(Duration::from_secs(if listed.is_ok() { 2 } else { 1800 })).await;
                continue;
            };
            store.tried(&stretch.key, now())?;
            let result = read(&store, &config, stretch.clone()).await;
            let wait = match result.as_ref().err().map(|e| e.downcast_ref::<Trouble>()) {
                // Old history can wait, so it leaves room for everything else.
                None if stretch.last < now() - 86400 => 5,
                None => 0,
                Some(Some(Trouble::Limit)) => 1800,
                Some(Some(Trouble::Answer(_))) => {
                    // Trying the same text again soon would only use up the plan.
                    store.tried(&stretch.key, now() + 6 * 3600)?;
                    5
                }
                Some(_) => 60,
            };
            model::report(&store, "reading conversations", &result);
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
    }
}

// ---- Looking for new messages ----

fn look(store: &Store, config: &Config) -> Result<()> {
    let t3 = t3_database();
    let in_t3 = t3.as_ref().map(t3_conversations).transpose()?.unwrap_or_default();
    if config.reads("t3")
        && let Some(db) = &t3
    {
        look_t3(store, config, db)?;
    }
    let mut files = Vec::new();
    if config.reads("codex") {
        for folder in ["sessions", "archived_sessions"] {
            find_files(&config::home().join(".codex").join(folder), 3, &mut files);
        }
    }
    if config.reads("claude") {
        find_files(&config::home().join(".claude/projects"), 1, &mut files);
    }
    find_files(&sources::folder(), 1, &mut files);
    let imported = codex_imports();
    for path in files {
        let Ok(about) = path.metadata() else { continue };
        let changed = about.modified()?.duration_since(UNIX_EPOCH)?.as_secs() as i64;
        let place = store.place(&path.to_string_lossy())?;
        if changed < config.conversations_since || (place.changed == changed && place.size == about.len() as i64) {
            continue;
        }
        if let Err(e) = look_file(store, config, &path, place, changed, |id| in_t3.contains(id) || imported.contains(id)) {
            eprintln!("cannot read {}: {e:#}", path.display());
        }
    }
    Ok(())
}

fn find_files(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    for item in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if path.is_dir() {
            if depth > 0 {
                find_files(&path, depth - 1, found);
            }
        } else if path.to_string_lossy().ends_with(".jsonl") || path.to_string_lossy().ends_with(".jsonl.zst") {
            found.push(path);
        }
    }
}

/// Adds new messages of a place, given as where they are and when, to its stretches. A pause begins a new stretch.
fn add(store: &Store, place: &mut Place, source: &str, conversation: &str, name: &str, messages: &[(i64, i64)]) -> Result<()> {
    let mut current = store.stretch(&place.stretch)?;
    for &(offset, time) in messages {
        match &mut current {
            Some(s) if time - s.last <= PAUSE => s.last = s.last.max(time),
            _ => {
                let new = Stretch {
                    key: format!("{source}:{conversation}:{time}"), source: source.into(), conversation: conversation.into(),
                    place: name.into(), offset, start: time, last: time, tail: time,
                };
                if let Some(ended) = current.replace(new) {
                    store.saw_stretch(&ended)?;
                }
            }
        }
    }
    if let Some(s) = current {
        store.saw_stretch(&s)?;
        place.last = s.last;
        place.stretch = s.key;
    }
    Ok(())
}

fn look_file(store: &Store, config: &Config, path: &Path, mut place: Place, changed: i64, skip: impl Fn(&str) -> bool) -> Result<()> {
    let name = path.to_string_lossy().into_owned();
    let packed = name.ends_with(".zst");
    let Some((source, id)) = whose(path)?.filter(|(_, id)| !skip(id)) else {
        let size = path.metadata()?.len() as i64;
        return store.set_place(&name, &Place { size, changed, ..place });
    };
    // Conversation files only grow at the end. Packed ones never change.
    let from = if packed || path.metadata()?.len() < place.size as u64 { 0 } else { place.size };
    if from == 0 {
        place = Place::default();
    }
    let mut messages = Vec::new();
    let end = lines(path, from, |offset, line| {
        let found = message(&source, line).filter(|m| m.time >= config.conversations_since);
        messages.extend(found.map(|m| (offset, m.time)));
        Ok(true)
    })?;
    add(store, &mut place, &source, &id, &name, &messages)?;
    place.size = if packed { path.metadata()?.len() as i64 } else { end };
    place.changed = changed;
    store.set_place(&name, &place)
}

/// Calls `each` with every whole line after `from`, and where it begins. Returns where the last whole line ends.
pub(crate) fn lines(path: &Path, from: i64, mut each: impl FnMut(i64, &str) -> Result<bool>) -> Result<i64> {
    let mut file = File::open(path)?;
    let mut reader: Box<dyn BufRead> = if path.extension().is_some_and(|e| e == "zst") {
        Box::new(BufReader::with_capacity(1 << 18, zstd::Decoder::new(file)?))
    } else {
        file.seek(SeekFrom::Start(from as u64))?;
        Box::new(BufReader::with_capacity(1 << 18, file))
    };
    let (mut at, mut line) = (from, Vec::new());
    loop {
        line.clear();
        let n = reader.read_until(b'\n', &mut line)?;
        if n == 0 || line.last() != Some(&b'\n') {
            return Ok(at);
        }
        if !each(at, &String::from_utf8_lossy(&line))? {
            return Ok(at);
        }
        at += n as i64;
    }
}

/// Which program a file belongs to, and the conversation's id. None when no person typed in it.
fn whose(path: &Path) -> Result<Option<(String, String)>> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(app) = sources::app(path) {
        return Ok(Some((app, name.trim_end_matches(".jsonl").to_string())));
    }
    if !name.starts_with("rollout-") {
        return Ok(Some(("Claude".into(), name.trim_end_matches(".jsonl").to_string())));
    }
    let mut about = Value::Null;
    lines(path, 0, |_, line| {
        about = serde_json::from_str(line).unwrap_or_default();
        Ok(false)
    })?;
    let about = &about["payload"];
    let by_person = about["parent_thread_id"].is_null()
        && about["source"]["subagent"].is_null()
        && matches!(about["thread_source"].as_str(), None | Some("user"));
    Ok(about["id"].as_str().filter(|_| by_person).map(|id| ("Codex".into(), id.to_string())))
}

/// Chats that Codex copied from other programs carry the time of the copy, so they are left out.
fn codex_imports() -> HashSet<String> {
    let read = || serde_json::from_slice::<Value>(&fs::read(config::home().join(".codex/external_agent_session_imports.json")).ok()?).ok();
    let imports = read().unwrap_or_default();
    imports["records"].as_array().into_iter().flatten().filter_map(|r| r["imported_thread_id"].as_str().map(str::to_string)).collect()
}

// ---- T3 Code ----

pub(crate) fn t3_database() -> Option<Connection> {
    let path = config::home().join(".t3/userdata/statev2.sqlite");
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_secs(5)).ok()?;
    Some(db)
}

/// Codex and Claude conversations that T3 Code runs. They are read from T3 Code, never twice.
fn t3_conversations(db: &Connection) -> Result<HashSet<String>> {
    let mut found = HashSet::new();
    let mut query = db.prepare("select payload_json from orchestration_v2_projection_provider_threads").context("T3 Code keeps its data in a new way")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let thread: Value = serde_json::from_str(row.get_ref(0)?.as_str()?).unwrap_or_default();
        found.extend(thread["nativeThreadRef"].as_object().into_iter().flatten().filter_map(|(_, v)| v.as_str().map(str::to_string)));
    }
    Ok(found)
}

fn iso(time: i64) -> String {
    DateTime::from_timestamp(time, 0).unwrap_or_default().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(crate) fn seconds(iso: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(iso).ok().map(|t| t.timestamp())
}

const T3_TYPED: &str = "from orchestration_v2_projection_messages m where m.thread_id = ?1 and m.created_at >= ?2 and m.streaming = 0
  and (m.role = 'assistant' or (m.role = 'user' and json_extract(m.payload_json, '$.createdBy') = 'user')) order by m.created_at";

fn look_t3(store: &Store, config: &Config, db: &Connection) -> Result<()> {
    let sql = "select thread_id, updated_at from orchestration_v2_projection_threads
        where updated_at >= ?1 and coalesce(json_extract(payload_json, '$.lineage.relationshipToParent'), '') != 'subagent'";
    let mut query = db.prepare(sql)?;
    let threads: Vec<(String, String)> = query.query_map([iso(config.conversations_since)], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut messages = db.prepare(&format!("select m.created_at {T3_TYPED}"))?;
    for (id, updated) in threads {
        let name = format!("t3:{id}");
        let mut place = store.place(&name)?;
        let changed = seconds(&updated).unwrap_or(0);
        if place.changed == changed {
            continue;
        }
        let from = config.conversations_since.max(place.last);
        let times: Vec<String> = messages.query_map([&id, &iso(from)], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let new: Vec<(i64, i64)> = times.iter().filter_map(|t| seconds(t)).filter(|t| *t > place.last).map(|t| (0, t)).collect();
        add(store, &mut place, "T3 Code", &id, &name, &new)?;
        place.changed = changed;
        store.set_place(&name, &place)?;
    }
    let mut named = Vec::new();
    for mut e in store.without_ai()? {
        // An entry's id is its stretch's key, its start and a number.
        let stretch = e.id.rsplitn(3, ':').nth(2).map(|key| store.stretch(key)).transpose()?.flatten();
        e.ai = stretch.map(|s| t3_ais(db, &s.conversation, &e)).transpose()?.unwrap_or_default();
        if !e.ai.is_empty() {
            named.push(e);
        }
    }
    store.put(&[], &named)
}

/// The AIs that ran in a thread during an entry, in the order they began.
fn t3_ais(db: &Connection, thread: &str, e: &Entry) -> Result<String> {
    let sql = "select p.driver from orchestration_v2_projection_runs r join orchestration_v2_projection_provider_threads p using (provider_thread_id)
        where r.thread_id = ?1 and r.requested_at <= ?2 and coalesce(r.completed_at, '9') >= ?3 group by p.driver order by min(r.ordinal)";
    // A run begins a moment after the message that asks for it.
    let ais: Vec<String> = db.prepare(sql)?.query_map([thread, &iso(e.end + 5), &iso(e.start)], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(ais.join(","))
}

// ---- Reading messages ----

/// Text that programs put into a conversation, not the person.
static INSERTED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    ["system-reminder", "command-[a-z]+", "local-command[a-z-]*", "task-notification", "environment_context", "user_instructions", "INSTRUCTIONS"]
        .iter()
        .map(|tag| Regex::new(&format!(r"(?s)<{tag}\b[^>]*>.*?</{tag}>")).unwrap())
        .collect()
});

/// T3 Code writes what a person quotes or attaches as a link that only it understands.
static OWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(!?)\[([^\]\n]*)\]\((t3-[a-z]+://[^)\s]*)\)").unwrap());
static GAPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]*\n\s*\n[ \t]*").unwrap());

/// What was really written: without what programs put in, and quotes as Markdown knows them.
pub(crate) fn written(text: &str) -> String {
    let text = INSERTED.iter().fold(text.to_string(), |text, tag| tag.replace_all(&text, "").into_owned());
    let own = OWN.replace_all(&text, |found: &Captures| {
        let address = url::Url::parse(&found[3]).ok();
        let part = |name: &str| {
            let mut parts = address.iter().flat_map(|address| address.query_pairs());
            parts.find(|(key, _)| key == name).map(|(_, words)| words.trim().to_string()).unwrap_or_default()
        };
        match () {
            // How many pictures there are is said on its own.
            _ if &found[1] == "!" => String::new(),
            _ if found[3].starts_with("t3-citation:") => format!("\n\n> {}\n\n{}\n\n", part("text").replace('\n', "\n> "), part("comment")),
            _ => found[2].to_string(),
        }
    });
    if own == text { own.trim().to_string() } else { GAPS.replace_all(own.trim(), "\n\n").into_owned() }
}

fn clean(text: &str) -> String {
    written(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn parts(content: &Value) -> String {
    let texts = content.as_array().into_iter().flatten().filter_map(|p| p["text"].as_str());
    content.as_str().map(str::to_string).unwrap_or_else(|| texts.collect::<Vec<_>>().join("\n"))
}

fn message(source: &str, line: &str) -> Option<Message> {
    // Most lines are tool output, so look before parsing.
    let wanted = match source {
        "Codex" => line.contains("\"UserMessage\"") || line.contains("\"AgentMessage\""),
        _ => line.contains("\"type\":\"user\"") || line.contains("\"type\":\"assistant\""),
    };
    if !wanted {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let (person, text) = if source != "Codex" {
        if ["isSidechain", "isMeta", "isCompactSummary"].iter().any(|k| v[k] == true) {
            return None;
        }
        (match v["type"].as_str()? { "user" => true, "assistant" => false, _ => return None }, parts(&v["message"]["content"]))
    } else {
        let item = &v["payload"]["item"];
        let person = match item["type"].as_str()? { "UserMessage" => true, "AgentMessage" => false, _ => return None };
        (person, item["text"].as_str().map(str::to_string).unwrap_or_else(|| parts(&item["content"])))
    };
    let text = clean(&text);
    (!text.is_empty()).then_some(Message { time: seconds(v["timestamp"].as_str()?)?, person, text })
}

/// Messages of a stretch from its unfinished entry on, and the folder or project they are about.
fn messages(s: &Stretch) -> Result<(String, Vec<Message>)> {
    let (mut project, mut found) = (String::new(), Vec::new());
    if s.source == "T3 Code" {
        let db = t3_database().context("T3 Code's data cannot be opened")?;
        let sql = "select p.title from orchestration_v2_projection_threads t join projection_projects p using (project_id) where t.thread_id = ?1";
        project = db.query_row(sql, [&s.conversation], |r| r.get(0)).unwrap_or_default();
        // Work in the home folder arrives under the user name, which says nothing.
        if project.eq_ignore_ascii_case(&config::user()) {
            project.clear();
        }
        let mut query = db.prepare(&format!("select m.created_at, m.role, json_extract(m.payload_json, '$.text') {T3_TYPED}"))?;
        let mut rows = query.query([&s.conversation, &iso(s.tail)])?;
        while let Some(r) = rows.next()? {
            let time = seconds(&r.get::<_, String>(0)?).unwrap_or(0);
            if time > s.last {
                break;
            }
            let text = clean(&r.get::<_, Option<String>>(2)?.unwrap_or_default());
            if !text.is_empty() {
                found.push(Message { time, person: r.get::<_, String>(1)? == "user", text });
            }
        }
        return Ok((project, found));
    }
    let folder = |v: &Value| {
        let path = Path::new(v["cwd"].as_str()?);
        (path != config::home()).then(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))?
    };
    let path = Path::new(&s.place);
    if s.source == "Codex" {
        lines(path, 0, |_, line| {
            project = serde_json::from_str::<Value>(line).ok().and_then(|v| folder(&v["payload"])).unwrap_or_default();
            Ok(false)
        })?;
    }
    lines(path, s.offset, |_, line| {
        let Some(m) = message(&s.source, line) else { return Ok(true) };
        if m.time > s.last {
            return Ok(false);
        }
        if project.is_empty() {
            project = serde_json::from_str::<Value>(line).ok().and_then(|v| folder(&v)).unwrap_or_default();
        }
        if m.time >= s.tail {
            found.push(m);
        }
        Ok(true)
    })?;
    Ok((project, found))
}

/// Messages as lines for the model, and how many of them fit into one question.
fn numbered(all: &[Message], others: &str) -> (String, usize) {
    let mut text = String::new();
    for (i, m) in all.iter().enumerate() {
        // What an agent says last, before the person writes again, tells what came of it.
        let limit = if m.person || all.get(i + 1).is_none_or(|next| next.person) { 1500 } else { 500 };
        let mut words: String = redact(&m.text).chars().take(limit).collect();
        if words.len() < m.text.len() && words.chars().count() == limit {
            words += " ...";
        }
        let when = DateTime::from_timestamp(m.time, 0).unwrap_or_default().with_timezone(&Local);
        let line = format!("#{} [{}] {}: {words}\n", i + 1, when.format("%H:%M"), if m.person { "Person" } else { others });
        if text.len() + line.len() > PART && i > 0 {
            return (text, i);
        }
        text += &line;
    }
    (text, all.len())
}

// ---- What the person asked for ----

/// The list so far, for the model.
fn asked(tasks: &[Task]) -> String {
    let lines = tasks.iter().skip(tasks.len().saturating_sub(150)).map(|t| format!("{}. [{}] {}\n", t.number(), t.state, t.text));
    if tasks.is_empty() { "The list so far is empty.\n".into() } else { format!("The list so far:\n{}", lines.collect::<String>()) }
}

/// The tasks that an answer adds or changes.
fn told(conversation: &str, tasks: &[Task], answer: &Value, all: &[Message]) -> Vec<Task> {
    let mut last = tasks.iter().map(Task::number).max().unwrap_or(0);
    let mut new: Vec<Task> = Vec::new();
    for v in answer.as_array().into_iter().flatten() {
        let message = |key: &str| v[key].as_u64().map(|n| (n as usize).clamp(1, all.len()) - 1);
        let mut words = model::text(v, "text");
        if words.chars().count() > 120 {
            words = words.chars().take(117).collect::<String>() + "...";
        }
        let state = v["state"].as_str().filter(|s| STATES.contains(s));
        let by = message("by").map(|i| all[i].time);
        if let Some(n) = v["n"].as_i64() {
            let Some(old) = tasks.iter().find(|t| t.number() == n) else { continue };
            let task = Task {
                text: if words.is_empty() { old.text.clone() } else { words },
                state: state.unwrap_or(&old.state).into(),
                at: by.unwrap_or(all[all.len() - 1].time).max(old.asked),
                ..old.clone()
            };
            if task.text != old.text || task.state != old.state {
                new.push(task);
            }
            continue;
        }
        let known = |t: &Task| t.text.to_lowercase() == words.to_lowercase();
        if words.is_empty() || tasks.iter().any(known) || new.iter().any(known) {
            continue;
        }
        // Only the person asks for something.
        let Some(from) = message("asked").and_then(|i| (0..=i).rev().find(|i| all[*i].person)).or_else(|| all.iter().position(|m| m.person)) else { continue };
        let (state, asked) = (state.unwrap_or("open"), all[from].time);
        last += 1;
        new.push(Task {
            id: format!("{conversation}:{last}"), text: words, state: state.into(), asked,
            at: if state == "open" { asked } else { by.unwrap_or(all[all.len() - 1].time).max(asked) }, ..Task::default()
        });
    }
    new
}

/// Reads through a conversation from its beginning for what the person asked for in it.
pub async fn list(store: &Store, config: &Config, conversation: &str) -> Result<()> {
    let parts = store.stretches(conversation)?;
    let config = config.clone();
    let mut all = tokio::task::spawn_blocking(move || {
        let mut all = Vec::new();
        for s in parts.iter().filter(|s| allowed(&config, s) && (s.source == "T3 Code" || Path::new(&s.place).exists())) {
            all.extend(messages(s)?.1);
        }
        anyhow::Ok(all)
    }).await??;
    // Between two messages of the person only what the agent said last counts here.
    let keep: Vec<bool> = (0..all.len()).map(|i| all[i].person || all.get(i + 1).is_none_or(|m: &Message| m.person)).collect();
    let mut keep = keep.into_iter();
    all.retain(|_| keep.next().unwrap_or(false));
    let upto = all.last().map_or(0, |m| m.time);
    let mut tasks = Vec::new();
    while all.iter().any(|m| m.person) {
        let (text, used) = numbered(&all, "Agent");
        let rules = format!("You read a person's conversation with a coding agent.\n{TASKS}Messages are numbered. Answer only with JSON: {{\"tasks\":[]}}");
        let answer = model::ask(store, &rules, &format!("{}{text}", asked(&tasks)), &[]).await?;
        for t in told(conversation, &tasks, &answer["tasks"], &all[..used]) {
            tasks.retain(|old| old.id != t.id);
            tasks.push(t);
        }
        tasks.sort_by_key(|t| (t.asked, t.number()));
        all.drain(..used);
    }
    store.list(conversation, upto, &tasks)
}

/// Other apps hold conversations between people.
fn by_agent(source: &str) -> bool {
    ["T3 Code", "Codex", "Claude"].contains(&source)
}

fn allowed(config: &Config, s: &Stretch) -> bool {
    match s.source.as_str() {
        "T3 Code" => config.reads("t3"),
        "Codex" => config.reads("codex"),
        "Claude" => config.reads("claude"),
        _ => true,
    }
}

// ---- Splitting a stretch into entries ----

async fn read(store: &Store, config: &Config, s: Stretch) -> Result<()> {
    // T3 Code may have taken note of this conversation only after its file was found.
    if s.source != "T3 Code" && t3_database().map(|db| t3_conversations(&db)).transpose()?.is_some_and(|ids| ids.contains(&s.conversation)) {
        return store.finished(&s.key, i64::MAX, s.tail);
    }
    if !allowed(config, &s) {
        return store.finished(&s.key, i64::MAX, s.tail);
    }
    let found = {
        let s = s.clone();
        tokio::task::spawn_blocking(move || if s.source != "T3 Code" && !Path::new(&s.place).exists() { Ok(None) } else { messages(&s).map(Some) }).await??
    };
    // The file was moved or deleted. If it was moved, looking for files gives this stretch its new place.
    let Some((project, mut all)) = found else { return store.tried(&s.key, now() + 6 * 3600) };

    let agent = by_agent(&s.source);
    let (text, used) = numbered(&all, if agent { "Agent" } else { "Other" });
    let after = all.get(used).map(|m| m.time);
    all.truncate(used);
    let done = if after.is_some() { all.last().map_or(s.last, |m| m.time) } else { s.last };

    let old = store.stretch_entries(&s.key, s.tail)?;
    // An agent may work on for hours after the person's last message. That still belongs to the entry before.
    let person = !old.is_empty() || all.iter().any(|m| m.person);
    let conversation = format!("{}:{}", s.source, s.conversation);
    // Old conversations get their list only when someone asks for it. One that goes on has to be read from its beginning first.
    let mut listed = store.listed(&conversation)?;
    if !listed && agent && person && s.last > now() - LISTED {
        let new = s.tail <= s.start && store.stretches(&conversation)?.first().is_none_or(|first| first.key == s.key);
        if !new {
            list(store, config, &conversation).await?;
        }
        listed = true;
    }
    let tasks = if listed { Some(store.tasks(&conversation)?) } else { None };
    let (mut entries, answer) = if person { split(store, &project, &text, &all, &s, tasks.as_deref()).await? } else { Default::default() };
    if let Some(tasks) = tasks.filter(|_| person) {
        store.list(&conversation, done, &told(&conversation, &tasks, &answer, &all))?;
    }
    if entries.is_empty() {
        return store.finished(&s.key, done, after.unwrap_or(s.tail));
    }
    if let Some(db) = t3_database().filter(|_| s.source == "T3 Code") {
        for e in &mut entries {
            e.ai = t3_ais(&db, &s.conversation, e)?;
        }
    }
    store.put(&old, &entries)?;
    // The last entry may go on in the next part, unless it already fills this whole part.
    let begins = entries.last().map(|e| e.start).unwrap_or(s.tail);
    let tail = match after {
        Some(next) if begins <= all[0].time => next,
        _ => begins,
    };
    store.finished(&s.key, done, tail)?;
    if after.is_some() {
        store.tried(&s.key, 0)?;
    }
    Ok(())
}

/// The entries of these messages, and what has changed in the list of tasks if there is one.
async fn split(store: &Store, project: &str, text: &str, all: &[Message], s: &Stretch, tasks: Option<&[Task]>) -> Result<(Vec<Entry>, Value)> {
    let mut rules = format!("{PROMPT}\n{}", model::names(store)?);
    if !by_agent(&s.source) {
        rules += &format!("\n{}", OTHERS.replace("{app}", &s.source));
    }
    if tasks.is_some() {
        rules += &format!("\nThen the second part of the answer. {TASKS}Put these into the same JSON: {{\"entries\":[],\"tasks\":[]}}");
    }
    let mut text = if project.is_empty() { text.to_string() } else { format!("Folder of the conversation: {project}\n{text}") };
    let before = store.project_before(&format!("{}:{}", s.source, s.conversation), all[0].time)?;
    if !before.is_empty() {
        text = format!("Project of the conversation until now: {before}\n{text}");
    }
    if let Some(tasks) = tasks {
        text = format!("{}{text}", asked(tasks));
    }
    let (mut ranges, mut changed) = (Vec::new(), Value::Null);
    for _ in 0..2 {
        let answer = model::ask(store, &rules, &text, &[]).await?;
        changed = answer["tasks"].clone();
        let list = answer["entries"].as_array().ok_or_else(|| Trouble::Answer("no entries".into()))?;
        ranges = list.iter().filter_map(|v| {
            let number = |key: &str| v[key].as_u64().map(|n| (n as usize).clamp(1, all.len()) - 1);
            let (from, to) = (number("from")?, number("to")?);
            Some((from.min(to), from.max(to), model::entry(v, &s.source)?))
        }).collect::<Vec<_>>();
        ranges.sort_by_key(|r| r.0);
        let covered = |i: usize| ranges.iter().any(|(from, to, _)| (*from..=*to).contains(&i));
        if ranges.is_empty() || all.iter().enumerate().all(|(i, m)| !m.person || covered(i)) {
            break;
        }
    }
    // Whatever is still not covered joins the entry before it, or the first one.
    if let Some(first) = ranges.first_mut() {
        first.0 = 0;
    }
    for i in 0..ranges.len() {
        let next = ranges.get(i + 1).map_or(all.len(), |r| r.0);
        ranges[i].1 = ranges[i].1.max(next.saturating_sub(1));
    }
    let mut taken = HashMap::new();
    let entries = ranges.into_iter().map(|(from, to, entry)| {
        let start = all[from].time;
        let same = taken.entry(start).and_modify(|n| *n += 1).or_insert(0);
        Entry { id: format!("{}:{start}:{same}", s.key), start, end: all[to].time.max(start), ..entry }
    }).collect();
    Ok((entries, changed))
}

/// Programs on this computer with conversations to read, for the questions during setup.
pub fn available() -> Vec<(&'static str, &'static str)> {
    let home = config::home();
    [("codex", "Codex", ".codex/sessions"), ("claude", "Claude Code", ".claude/projects"), ("t3", "T3 Code", ".t3/userdata/statev2.sqlite")]
        .into_iter()
        .filter(|(_, _, path)| home.join(path).exists())
        .map(|(id, name, _)| (id, name))
        .collect()
}
