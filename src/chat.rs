//! A whole conversation for the reader on the phone: what was said, and what was done in between.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::conversations::{INSERTED, lines, parts, seconds, t3_database};
use crate::store::{Store, Stretch};

/// How long one text may be at most.
const MOST: usize = 60_000;
const ITEMS: &str = "orchestration_v2_projection_turn_items";
/// How much of one of T3 Code's steps is read for its line, in bytes, and how many read at once.
const FRONT: u64 = 16_000;
const READERS: usize = 16;

/// Answers the phone: with a conversation, or with what one of its steps was given and gave back.
pub fn answer(store: &Store, question: &Value) -> Result<Value> {
    let found = question["chat"].as_str().map(|key| store.stretch(key)).transpose()?.flatten();
    let Some(s) = found.filter(|s| s.source == "T3 Code" || Path::new(&s.place).exists()) else {
        return Ok(json!({ "gone": true }));
    };
    let t3 = s.source == "T3 Code";
    if let Some(id) = question["step"].as_str() {
        return Ok(json!({ "boxes": if t3 { t3_boxes(id)? } else { file_boxes(&s, id)? } }));
    }
    if let Some(ids) = question["steps"].as_array().filter(|_| t3) {
        return Ok(json!({ "steps": t3_steps(&ids.iter().filter_map(Value::as_str).collect::<Vec<_>>())? }));
    }
    let (name, parts) = if t3 { t3_parts(&s)? } else { file_parts(&s)? };
    Ok(json!({ "name": name, "source": s.source, "parts": parts }))
}

fn cut(text: &str) -> String {
    let mut short: String = text.chars().take(MOST).collect();
    if short.len() < text.len() {
        short += " …";
    }
    short
}

fn said(kind: &str, at: i64, text: &str, pictures: usize) -> Option<Value> {
    let text = INSERTED.iter().fold(text.to_string(), |text, tag| tag.replace_all(&text, "").into_owned());
    let text = cut(text.trim());
    (!text.is_empty() || pictures > 0).then(|| json!({ "kind": kind, "at": at, "text": text, "pictures": pictures }))
}

fn done(id: &str, kind: &str, at: i64, title: &str, bad: bool) -> Value {
    let title: String = title.trim().lines().next().unwrap_or_default().chars().take(160).collect();
    json!({ "id": id, "kind": kind, "at": at, "title": title, "bad": bad })
}

/// What a tool does, in words.
fn act(name: &str, input: &Value) -> (&'static str, String) {
    let first = |keys: &[&str]| keys.iter().filter_map(|key| input[*key].as_str()).find(|words| !words.is_empty()).unwrap_or_default().to_string();
    let file = || Path::new(&first(&["file_path", "path"])).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    match name {
        "Bash" | "shell" | "exec_command" => ("run", first(&["description", "command", "cmd"])),
        "Read" => ("read", format!("Read {}", file())),
        "Edit" | "MultiEdit" | "NotebookEdit" => ("edit", format!("Edited {}", file())),
        "Write" => ("edit", format!("Wrote {}", file())),
        "Grep" | "Glob" | "ToolSearch" => ("search", format!("Searched for {}", first(&["pattern", "query"]))),
        "WebSearch" | "WebFetch" => ("web", first(&["query", "url"])),
        "Task" | "Agent" => ("agent", first(&["description"])),
        _ => ("tool", name.trim_start_matches("mcp__").replace("__", ": ").replace('_', " ")),
    }
}

/// Text as it is, a list of texts joined, anything else as JSON.
fn words(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        _ if !parts(v).is_empty() => parts(v),
        _ if v["content"].is_array() => words(&v["content"]),
        _ => serde_json::to_string_pretty(v).unwrap_or_default(),
    }
}

fn boxes(all: Vec<(&str, String)>) -> Vec<Value> {
    all.into_iter().filter(|(_, text)| !text.trim().is_empty()).map(|(name, text)| json!([name, cut(&text)])).collect()
}

// ---- T3 Code ----

fn t3_parts(s: &Stretch) -> Result<(String, Vec<Value>)> {
    let db = t3_database().context("T3 Code's data cannot be opened")?;
    let name = db.query_row("select title from orchestration_v2_projection_threads where thread_id = ?1", [&s.conversation], |r| r.get(0)).unwrap_or_default();
    // Asked like this, T3 Code's own indexes know all of it and none of the large steps has to be opened.
    let items = db
        .prepare(&format!(
            "select rowid, turn_item_id, type, status, case when type = 'dynamic_tool' and json_valid(payload_json) then json_extract(payload_json, '$.toolName') end, ordinal
                from {ITEMS} where run_id in (select run_id from {ITEMS} where thread_id = ?1) and +thread_id = ?1 and parent_item_id is null and inline_work_output >= 0
            union all select rowid, turn_item_id, type, status, null, ordinal from {ITEMS} where thread_id = ?1 and +run_id is null and inline_work_output >= 0
            order by 6"
        ))?
        .query_map([&s.conversation], |r| Ok(Item { row: r.get(0)?, id: r.get(1)?, kind: r.get(2)?, bad: r.get::<_, String>(3)? == "failed", tool: r.get(4)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let all = many(&items, |db, item| {
        Ok(match item.kind.as_str() {
            "user_message" | "assistant_message" | "error" => t3_part(item, &t3_item(db, item.row, u64::MAX)?),
            _ => t3_part(item, &Value::Null),
        })
    })?;
    Ok((name, all.into_iter().flatten().collect()))
}

/// What some steps were, which T3 Code's index does not say.
fn t3_steps(ids: &[&str]) -> Result<Vec<Value>> {
    let all = many(ids, |db, id| {
        let found = db
            .prepare_cached(&format!("select rowid, type, status from {ITEMS} where turn_item_id = ?1"))?
            .query_row([id], |r| Ok(Item { row: r.get(0)?, id: id.to_string(), kind: r.get(1)?, bad: r.get::<_, String>(2)? == "failed", tool: None }))
            .optional()?;
        Ok(match found {
            Some(item) => t3_part(&item, &t3_item(db, item.row, FRONT)?),
            None => None,
        })
    })?;
    Ok(all.into_iter().flatten().collect())
}

struct Item {
    row: i64,
    id: String,
    kind: String,
    bad: bool,
    tool: Option<String>,
}

/// They lie scattered over a database of many gigabytes, so several are read at once.
fn many<T: Sync, U: Send>(all: &[T], read: impl Fn(&Connection, &T) -> Result<U> + Sync) -> Result<Vec<U>> {
    let some = |some: &[T]| {
        let db = t3_database().context("T3 Code's data cannot be opened")?;
        some.iter().map(|one| read(&db, one)).collect::<Result<Vec<U>>>()
    };
    std::thread::scope(|scope| {
        let readers: Vec<_> = all.chunks(all.len().div_ceil(READERS).max(1)).map(|part| scope.spawn(|| some(part))).collect();
        let read: Result<Vec<_>> = readers.into_iter().map(|reader| reader.join().expect("reads T3 Code's data")).collect();
        Ok(read?.into_iter().flatten().collect())
    })
}

/// One item. What a tool gave back comes last and can be huge, so of a step only the front is read.
fn t3_item(db: &Connection, row: i64, most: u64) -> Result<Value> {
    let mut text = Vec::new();
    db.blob_open("main", ITEMS, "payload_json", row, true)?.take(most).read_to_end(&mut text)?;
    Ok(front(&String::from_utf8_lossy(&text)))
}

fn t3_part(item: &Item, v: &Value) -> Option<Value> {
    let Item { id, bad, .. } = item;
    let word = |key: &str| v[key].as_str().unwrap_or_default();
    let first = |keys: [&str; 2]| keys.map(word).into_iter().find(|w| !w.is_empty()).unwrap_or_default();
    let at = seconds(word("startedAt")).unwrap_or(0);
    let step = |kind: &str, title: &str| Some(done(id, kind, at, title, *bad));
    match item.kind.as_str() {
        "user_message" => said("person", at, word("text"), v["attachments"].as_array().map_or(0, Vec::len)),
        "assistant_message" => said("ai", at, word("text"), 0),
        "reasoning" => step("think", word("text")),
        "command_execution" => step("run", first(["description", "input"])),
        "dynamic_tool" => {
            let (kind, title) = act(item.tool.as_deref().unwrap_or(word("toolName")), &v["input"]);
            step(kind, if v.is_null() { "" } else { &title })
        }
        "file_change" => step("edit", &word("fileName").rsplit('/').next().map(|name| format!("Edited {name}")).filter(|_| !v.is_null()).unwrap_or_default()),
        "web_search" => step("web", v["patterns"][0].as_str().unwrap_or_default()),
        "subagent" => step("agent", first(["title", "prompt"])),
        "compaction" => Some(done("", "note", at, "Earlier messages were summarised", false)),
        "error" => Some(done("", "note", at, v["failure"]["message"].as_str().unwrap_or("Something went wrong"), true)),
        _ => None,
    }
}

/// JSON of which only the front may be there: what comes before the cut, closed again.
fn front(text: &str) -> Value {
    let (mut open, mut whole, mut quoted, mut escaped) = (String::new(), (0, String::new()), false, false);
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '{' => open.insert(0, '}'),
            '[' => open.insert(0, ']'),
            '}' | ']' => drop(open.remove(0)),
            ',' => whole = (i, open.clone()),
            _ => {}
        }
    }
    let closed = if open.is_empty() { text.to_string() } else { format!("{}{}", &text[..whole.0], whole.1) };
    serde_json::from_str(&closed).unwrap_or_default()
}

fn t3_boxes(id: &str) -> Result<Vec<Value>> {
    let db = t3_database().context("T3 Code's data cannot be opened")?;
    let text: String = db.query_row(&format!("select payload_json from {ITEMS} where turn_item_id = ?1"), [id], |r| r.get(0))?;
    let v: Value = serde_json::from_str(&text)?;
    let of = |key: &str| words(&v[key]);
    Ok(boxes(match v["type"].as_str().unwrap_or_default() {
        "reasoning" => vec![("", of("text"))],
        "command_execution" => vec![("Command", of("input")), ("Output", of("output"))],
        "file_change" => vec![("Change", of("diffStr"))],
        "web_search" => vec![("Search", of("patterns")), ("Results", of("results"))],
        "subagent" => vec![("Task", of("prompt")), ("Result", of("result"))],
        _ => vec![("Request", of("input")), ("Response", of("output"))],
    }))
}

// ---- Claude and Codex ----

fn file_parts(s: &Stretch) -> Result<(String, Vec<Value>)> {
    let (mut name, mut all, mut places) = (String::new(), Vec::new(), HashMap::new());
    lines(Path::new(&s.place), 0, |_, line| {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Ok(true) };
        let at = v["timestamp"].as_str().and_then(seconds).unwrap_or(0);
        if let Some(title) = ["customTitle", "aiTitle"].iter().find_map(|key| v[*key].as_str()) {
            name = title.to_string();
        }
        if s.source == "Claude" { claude(&v, at, &mut all, &mut places) } else { codex(&v, at, &mut all) }
        Ok(true)
    })?;
    Ok((name, all))
}

fn claude(v: &Value, at: i64, all: &mut Vec<Value>, places: &mut HashMap<String, usize>) {
    let kind = match v["type"].as_str() {
        Some("user") => "person",
        Some("assistant") => "ai",
        _ => return,
    };
    if ["isSidechain", "isMeta", "isCompactSummary"].iter().any(|key| v[key] == true) {
        return;
    }
    let content = &v["message"]["content"];
    let pieces = || content.as_array().into_iter().flatten();
    all.extend(said(kind, at, &parts(content), pieces().filter(|piece| piece["type"] == "image").count()));
    for piece in pieces() {
        let id = |key: &str| piece[key].as_str().unwrap_or_default();
        match piece["type"].as_str() {
            Some("thinking") => all.push(done(v["uuid"].as_str().unwrap_or_default(), "think", at, id("thinking"), false)),
            Some("tool_use") => {
                let (kind, title) = act(id("name"), &piece["input"]);
                places.insert(id("id").to_string(), all.len());
                all.push(done(id("id"), kind, at, &title, false));
            }
            Some("tool_result") if piece["is_error"] == true => {
                if let Some(place) = places.get(id("tool_use_id")) {
                    all[*place]["bad"] = true.into();
                }
            }
            _ => {}
        }
    }
}

fn codex(v: &Value, at: i64, all: &mut Vec<Value>) {
    let item = &v["payload"]["item"];
    let id = item["id"].as_str().unwrap_or_default();
    let bad = item["status"] == "failed" || item["exit_code"].as_i64().is_some_and(|code| code != 0);
    let word = |key: &str| item[key].as_str().unwrap_or_default();
    let text = || if word("text").is_empty() { parts(&item["content"]) } else { word("text").to_string() };
    all.extend(match item["type"].as_str().unwrap_or_default() {
        "UserMessage" => said("person", at, &text(), 0),
        "AgentMessage" => said("ai", at, &text(), 0),
        "Reasoning" => item["summary_text"][0].as_str().map(|text| done(id, "think", at, text.trim_matches('*'), false)),
        "CommandExecution" => Some(done(id, "run", at, item["command"].as_array().and_then(|all| all.last()?.as_str()).unwrap_or("Command"), bad)),
        "McpToolCall" => Some(done(id, "tool", at, &format!("{}: {}", word("server"), word("tool").replace('_', " ")), bad)),
        "FileChange" => {
            let files: Vec<_> = item["changes"].as_object().into_iter().flatten().filter_map(|(path, _)| Path::new(path).file_name()?.to_str()).collect();
            Some(done(id, "edit", at, &format!("Edited {}", files.join(", ")), bad))
        }
        "WebSearch" | "Extension" => Some(done(id, "web", at, word("query"), bad)),
        "ContextCompaction" => Some(done("", "note", at, "Earlier messages were summarised", false)),
        _ => None,
    });
}

fn file_boxes(s: &Stretch, id: &str) -> Result<Vec<Value>> {
    let mut all = Vec::new();
    lines(Path::new(&s.place), 0, |_, line| {
        let Some(v) = line.contains(id).then(|| serde_json::from_str::<Value>(line).ok()).flatten() else { return Ok(true) };
        let item = &v["payload"]["item"];
        if item["id"] == id {
            all.extend([
                ("", words(&item["summary_text"])),
                ("Command", words(&item["command"].as_array().and_then(|all| all.last()).cloned().unwrap_or_default())),
                ("Request", words(&item["arguments"])),
                ("Change", words(&item["changes"])),
                ("Output", words(&item["aggregated_output"])),
                ("Response", words(&item["result"])),
                ("Results", words(&item["results"])),
            ]);
            return Ok(false);
        }
        for piece in v["message"]["content"].as_array().into_iter().flatten() {
            match piece["type"].as_str() {
                Some("thinking") if v["uuid"] == id => all.push(("", words(&piece["thinking"]))),
                Some("tool_use") if piece["id"] == id && piece["name"] == "Bash" => all.push(("Command", words(&piece["input"]["command"]))),
                Some("tool_use") if piece["id"] == id => all.push(("Request", words(&piece["input"]))),
                Some("tool_result") if piece["tool_use_id"] == id => {
                    all.push(("Response", words(&piece["content"])));
                    return Ok(false);
                }
                _ => {}
            }
        }
        Ok(true)
    })?;
    Ok(boxes(all))
}
