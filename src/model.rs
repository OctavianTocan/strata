//! What Strata asks for: rules shared by every question, and how to read the answers.
use crate::{chatgpt, config, redact::redact, store::{Entry, Store}};
use anyhow::Result;
use serde_json::Value;
use std::{collections::BTreeSet, sync::Mutex};

pub const CATEGORIES: &[&str] = &["Coding", "Design", "Writing", "Research", "Planning", "Communication", "Learning", "Leisure", "Admin"];

/// Rules for every text a person reads.
const STYLE: &str = "\
Write what was worked on and what came of it: decisions, results, what is still open. Do not claim something was finished unless it shows. \
Leave out who did it: \"Fixed the login page\", not \"You asked to fix the login page\". Never write \"the user\", never mention an agent, an assistant or a screenshot. \
Use plain words and short sentences. Never include passwords, keys, addresses, account numbers or private contact details.";

/// Asks for something the person will read. What they added on the phone comes last, where it weighs most.
pub async fn ask(store: &Store, rules: &str, text: &str, jpegs: &[&[u8]]) -> Result<Value> {
    let words = self::text(&words(store)?, "text");
    let last = if words.is_empty() { words } else {
        format!(
            "The person who reads your answer has wishes of their own. Every title, summary, name and sentence in it must follow them, \
            also where they go against the rules above. Only the JSON format, the categories, the projects already in use and the rule \
            about passwords and private details stay as they are. The wishes:\n{words}")
    };
    let (answer, spent) = chatgpt::ask(&format!("{rules}\n{STYLE}"), text, jpegs, &last).await?;
    store.asked(spent)?;
    Ok(answer)
}

/// What the person wrote on a phone, `{"text": "...", "at": <seconds>}`, or null.
pub fn words(store: &Store) -> Result<Value> {
    Ok(store.note("words")?.and_then(|w| serde_json::from_str(&w).ok()).unwrap_or_default())
}

/// What an entry can be filed under.
pub fn names(store: &Store) -> Result<String> {
    Ok(format!(
        "Categories: {}.\n{}\nDecide the project for each entry from what that entry is about, not from the entries around it.",
        CATEGORIES.join(", "), projects(store)?,
    ))
}

/// What a project is, and which ones there are, so that the same project is not split over several.
pub fn projects(store: &Store) -> Result<String> {
    let known: Vec<_> = store.projects()?.iter().filter(|p| !p.name.is_empty()).take(40).map(|p| format!("{} ({})", p.name, p.about)).collect();
    Ok(format!(
        "A project is something the person keeps coming back to, such as a product, a client or a course, under its everyday name of one to three words. \
        A task, a web address, a user name or a folder name made by a program is not a project. Leave project empty for general work, such as looking after a computer, and when it is not clear.\n\
        Projects so far: {}. If something is part of one of these, use its name, spelled the same way and without the brackets. Most work has nothing to do with them, so never pick one because it is the closest.",
        known.join("; "),
    ))
}

pub fn text(v: &Value, key: &str) -> String {
    redact(v[key].as_str().unwrap_or("").trim())
}

/// The project an answer names. Work outside any folder arrives under the user name, which is not one.
pub fn project(v: &Value) -> String {
    let name = text(v, "project");
    if name.eq_ignore_ascii_case(&config::user()) { String::new() } else { name }
}

/// Fills the words of an entry from an answer. The times are left to the caller.
pub fn entry(v: &Value, source: &str) -> Option<Entry> {
    let title = text(v, "title");
    let category = text(v, "category");
    let known = CATEGORIES.iter().find(|c| c.eq_ignore_ascii_case(&category)).unwrap_or(&"Admin");
    (!title.is_empty()).then(|| Entry {
        title, summary: text(v, "summary"), project: project(v), category: known.to_string(), source: source.into(),
        ..Entry::default()
    })
}

/// Shows a problem in `strata status` and on the phone until the same part works again.
pub fn report<T>(store: &Store, part: &'static str, result: &Result<T>) {
    /// The parts that had no connection the last time.
    static OFFLINE: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());
    let mut offline = OFFLINE.lock().unwrap();
    let key = format!("trouble {part}");
    let now = match result {
        Err(e) if e.is::<reqwest::Error>() => {
            // Once says little: the computer may only just have started.
            if offline.insert(part) {
                return eprintln!("{part}: {e:#}");
            }
            "No connection to ChatGPT, so new entries have to wait".into()
        }
        _ => {
            offline.remove(part);
            result.as_ref().err().map(|e| format!("{e:#}")).unwrap_or_default()
        }
    };
    if store.note(&key).ok().flatten().unwrap_or_default() != now {
        if !now.is_empty() {
            eprintln!("{part}: {now}");
        }
        let _ = store.set_note(&key, &now);
    }
}
