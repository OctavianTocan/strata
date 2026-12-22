//! Memory files: plain Markdown that the person and their coding agents can read, in `~/.strata/memories`.
//!
//! Every ten minutes of screen activity gets one file. Every six hours are gathered into another.
use crate::{chatgpt, config, model, store::{Store, now}};
use anyhow::Result;
use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::{fmt::Write, fs, path::PathBuf, sync::Arc, time::Duration};

const SIX_HOURS: i64 = 6 * 3600;

const PROMPT: &str = "\
You gather notes about six hours of a person's work into one memory file that they and their coding agents will read later. \
Keep what stays useful: what each project was about, decisions with their reasons, results, preferences the person showed, what is still open. \
Leave out what no longer matters. Never add anything the notes do not say. \
Answer only with JSON: {\"title\":\"up to 8 words\",\"description\":\"one sentence\",\"memory\":\"Markdown list, one fact per line\",\"recording\":\"a short account in the order it happened\"}";

fn folder() -> Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let folder = config::dir().join("memories");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    Ok(folder)
}

fn slug(title: &str) -> String {
    let words: String = title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    words.split_whitespace().take(8).collect::<Vec<_>>().join("-")
}

fn clock(time: i64) -> String {
    DateTime::from_timestamp(time, 0).unwrap_or_default().with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()
}

fn stamp(time: i64) -> String {
    DateTime::<Utc>::from_timestamp(time, 0).unwrap_or_default().format("%Y-%m-%dT%H-%M-%S").to_string()
}

/// Writes one file. `v` holds title, description, memory and recording.
pub fn write(kind: &str, from: i64, to: i64, v: &Value, apps: &[String], sources: &[String]) -> Result<()> {
    let title = model::text(v, "title");
    let quoted = |s: &str| Value::from(s).to_string();
    let mut out = format!("---\ntitle: {}\ndescription: {}\napplications: {}\n---\n\n", quoted(&title), quoted(&model::text(v, "description")), Value::from(apps));
    write!(out, "## Memory summary\n\n{}\n\n", model::text(v, "memory"))?;
    write!(out, "## Recording summary\n\n{} to {}\n\n{}\n\n## Citations\n\n", clock(from), clock(to), model::text(v, "recording"))?;
    for source in sources {
        writeln!(out, "- {source}")?;
    }
    let id = &format!("{:08x}", rand::random::<u32>());
    config::write_private(&folder()?.join(format!("{}-{id}-{kind}-{}.md", stamp(from), slug(&title))), out.as_bytes())
}

pub async fn watch(store: Arc<Store>) -> Result<()> {
    loop {
        model::report(&store, "memory files", &gather(&store).await);
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

/// Gathers the oldest finished six hours that have no file yet.
async fn gather(store: &Store) -> Result<()> {
    let this = now() / SIX_HOURS * SIX_HOURS;
    let Some(from) = store.note("memory from")?.and_then(|n| n.parse::<i64>().ok()) else {
        return store.set_note("memory from", &this.to_string());
    };
    let to = from + SIX_HOURS;
    // Conversations are read a little later than they happen, so wait for them, but not forever.
    if from >= this || now() < to + 2400 || (store.waiting(from, to)? > 0 && now() < to + SIX_HOURS) {
        return Ok(());
    }
    let mut notes = String::new();
    let mut sources = Vec::new();
    for path in ten_minute_files(from, to)? {
        let file = fs::read_to_string(&path)?;
        notes += file.split("## Citations").next().unwrap_or("");
        sources.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
    }
    for e in store.between(from, to)? {
        if e.source != "Screen" {
            writeln!(notes, "{} [{}] {} ({}): {}", clock(e.start), e.project, e.title, e.source, e.summary)?;
            sources.push(format!("{} conversation, {}: {}", e.source, clock(e.start), e.title));
        }
    }
    if !notes.is_empty() {
        let v = chatgpt::ask(&format!("{PROMPT}\n{}", model::STYLE), &notes, &[]).await?;
        write("6h", from, to, &v, &[], &sources)?;
    }
    store.set_note("memory from", &to.to_string())
}

fn ten_minute_files(from: i64, to: i64) -> Result<Vec<PathBuf>> {
    let (from, to) = (stamp(from), stamp(to));
    let mut found: Vec<PathBuf> = fs::read_dir(folder()?)?.flatten().map(|f| f.path()).filter(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.contains("-10min-") && *name >= *from && *name < *to
    }).collect();
    found.sort();
    Ok(found)
}
