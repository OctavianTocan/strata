//! Suggests what to do next, from the last few days.
use crate::{chatgpt, model, store::{Store, now}};
use anyhow::Result;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

const PROMPT: &str = "\
You read a person's timeline of the last days and say what is still open. \
List up to five things worth doing next, the most useful first. Only list something the timeline shows as unfinished, waiting or planned, \
and leave out anything a later entry finished. Fewer is better than guessing; an empty list is fine. \
Answer only with JSON: {\"next\":[{\"title\":\"what to do, up to 10 words, starting with a verb\",\"why\":\"one short sentence\",\"project\":\"\"}]}";

pub async fn watch(store: Arc<Store>) -> Result<()> {
    let mut seen = 0;
    loop {
        let newest = store.newest_seq()?;
        if newest == seen {
            tokio::time::sleep(Duration::from_secs(60)).await;
            continue;
        }
        let result = suggest(&store).await;
        model::report(&store, "suggestions", &result);
        if result.is_ok() {
            seen = newest;
        }
        tokio::time::sleep(Duration::from_secs(if result.is_ok() { 3600 } else { 900 })).await;
    }
}

async fn suggest(store: &Store) -> Result<()> {
    let entries = store.between(now() - 3 * 86400, now() + 60)?;
    if entries.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = entries.iter().rev().take(150).rev().map(|e| {
        let when = chrono::DateTime::from_timestamp(e.start, 0).unwrap_or_default().with_timezone(&chrono::Local);
        format!("{} [{}] {}: {}", when.format("%a %H:%M"), e.project, e.title, e.summary)
    }).collect();
    let rules = format!("{PROMPT}\n{}\n{}", model::STYLE, model::names(store)?);
    let answer = chatgpt::ask(&rules, &lines.join("\n"), &[]).await?;
    let next: Vec<Value> = answer["next"].as_array().into_iter().flatten().take(5)
        .map(|n| json!({"title": model::text(n, "title"), "why": model::text(n, "why"), "project": model::project(n)}))
        .collect();
    store.set_note("next", &Value::from(next).to_string())
}
