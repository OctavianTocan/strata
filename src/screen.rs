//! Turns what is on the screen into timeline entries. Mac only.
//!
//! Pictures stay in memory, are never written to disk, and are thrown away before they are ten minutes old.
use crate::{config::Config, store::Store};
use anyhow::Result;
use std::sync::Arc;

#[cfg(not(target_os = "macos"))]
pub fn allowed() -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub async fn watch(_: Arc<Store>, _: Arc<Config>) -> Result<()> {
    std::future::pending().await
}

#[cfg(target_os = "macos")]
pub use mac::{allowed, watch};

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::{chatgpt, memory, model, screen_mac::{self as mac, Picture}, store::{Entry, now}};
    use chrono::{DateTime, Local};
    use std::time::Duration;

    pub use mac::allowed;

    const EVERY: Duration = Duration::from_secs(30);
    /// No picture gets older than this, whatever happens.
    const OLDEST: i64 = 600;
    /// Read the pictures this long after the first one, which leaves time for a second try.
    const READ_AFTER: i64 = 540;
    const PICTURES: usize = 6;

    const PROMPT: &str = "\
You see pictures of a person's screen from the last ten minutes, in order. Say what the person was working on, not what the screen looks like. \
If it is a continuation of the previous entry, set same to true and write title and summary for both together. A short look at something else does not end an entry. \
\"memory\" is a Markdown list of facts worth remembering later: decisions, results, preferences, open questions. Leave it empty when there are none. \
\"recording\" is a short account of what happened in order. \"description\" is one sentence about these ten minutes. \
Never repeat the text of private messages. \
Answer only with JSON: {\"same\":false,\"title\":\"up to 8 words\",\"summary\":\"one to three short sentences\",\"project\":\"\",\"category\":\"\",\"apps\":[\"\"],\"description\":\"\",\"memory\":\"\",\"recording\":\"\"}";

    pub async fn watch(store: Arc<Store>, config: Arc<Config>) -> Result<()> {
        if !config.screen {
            std::future::pending::<()>().await;
        }
        if !allowed() {
            wait_for_permission(&store).await?;
        }
        model::report(&store, "screen", &Ok(()));
        let mut pictures: Vec<Picture> = Vec::new();
        let mut ticks = tokio::time::interval(EVERY);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            pictures.retain(|p| now() - p.time < OLDEST);
            if !store.paused() && !mac::locked() && mac::idle_seconds() < 300.0 {
                let hide = config.hide_apps.clone();
                let taken = tokio::task::spawn_blocking(move || mac::capture(&hide)).await?;
                model::report(&store, "screen", &taken.as_ref().map(|_| ()).map_err(|e| anyhow::anyhow!("{e:#}")));
                // Pause may have been pressed while the picture was being taken.
                if let Ok(picture) = taken
                    && !store.paused()
                    && pictures.last().is_none_or(|last| last.differs(&picture))
                {
                    pictures.push(picture);
                }
            }
            if pictures.first().is_some_and(|p| now() - p.time >= READ_AFTER) {
                // A picture that turns ten minutes old while waiting is not worth waiting for.
                let left = (OLDEST - (now() - pictures[0].time)).clamp(0, 25) as u64;
                let result = tokio::time::timeout(Duration::from_secs(left), read(&store, &pictures)).await;
                let result = result.unwrap_or_else(|_| Err(anyhow::anyhow!("ChatGPT took too long")));
                if result.is_ok() {
                    pictures.clear();
                }
                model::report(&store, "reading the screen", &result);
            }
        }
    }

    /// macOS tells a running program nothing new about permissions, so ask through a fresh copy and then start again.
    async fn wait_for_permission(store: &Store) -> Result<()> {
        model::report(store, "screen", &Err::<(), _>(anyhow::anyhow!("Strata may not record the screen yet. Run: strata setup")));
        mac::request();
        let me = std::env::current_exe()?;
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if tokio::process::Command::new(&me).arg("screen-allowed").status().await?.success() {
                println!("screen recording was allowed, starting again");
                std::process::exit(0);
            }
        }
    }

    async fn read(store: &Store, pictures: &[Picture]) -> Result<()> {
        let (from, to) = (pictures[0].time, pictures[pictures.len() - 1].time + EVERY.as_secs() as i64);
        let last = store.last_screen_entry()?.filter(|e| from - e.end < 900);
        let count = pictures.len().min(PICTURES);
        let chosen: Vec<&Picture> = (0..count).map(|i| &pictures[i * (pictures.len() - 1) / (count - 1).max(1)]).collect();
        let clock = |t: i64| DateTime::from_timestamp(t, 0).unwrap_or_default().with_timezone(&Local).format("%H:%M:%S").to_string();
        let times: Vec<String> = chosen.iter().map(|p| clock(p.time)).collect();
        let before = match &last {
            Some(e) => format!("Previous entry: {} [{}] {}", e.title, e.project, e.summary),
            None => "There is no previous entry.".into(),
        };
        let text = format!("{before}\nThe pictures were taken at {}.", times.join(", "));
        let rules = format!("{PROMPT}\n{}\n{}", model::STYLE, model::names(store)?);
        let jpegs: Vec<&[u8]> = chosen.iter().map(|p| p.jpeg.as_slice()).collect();
        let v = chatgpt::ask(&rules, &text, &jpegs).await?;
        let entry = model::entry(&v, "Screen").ok_or_else(|| chatgpt::Trouble::Answer("no title".into()))?;
        let (id, start) = match last.filter(|_| v["same"] == true) {
            Some(e) => (e.id, e.start),
            None => (format!("screen:{from}"), from),
        };
        store.put(&[], &[Entry { id, start, end: to, ..entry }])?;
        let apps: Vec<String> = v["apps"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect();
        memory::write("10min", from, to, &v, &apps, &[format!("Screen, {} to {}", clock(from), clock(to))])
    }
}
