//! Strata in a window of its own, on the computer whose days it shows.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use rune::{KeyEvent, Tx};

use crate::base::base;
use crate::chat::Find;
use crate::state::{HOME, PROJECTS, Page, State, TIMELINE};

fn home() -> Result<PathBuf> {
    std::env::home_dir().context("no home folder")
}

/// The window's own record, beside the one of the program that writes the days down.
pub fn file() -> Result<PathBuf> {
    let folder = home()?.join(".strata");
    std::fs::create_dir_all(&folder)?;
    Ok(folder.join("window.db"))
}

/// Gets to know the computer it runs on the way a phone does, only that nobody has to scan anything.
pub fn meet() {
    if !base().store.hosts().is_ok_and(|hosts| hosts.is_empty()) {
        return;
    }
    std::thread::spawn(|| {
        let mut program = Command::new(home().ok()?.join(".local/bin/strata"));
        let mut pair = program.arg("pair").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        for line in BufReader::new(pair.stdout.take()?).lines().map_while(Result::ok) {
            if let Some(at) = line.find("https://").or(line.find("strata://")) {
                base().met(line[at..].to_string(), true);
            }
        }
        pair.wait().ok()
    });
}

/// The keys a computer has for what a phone does with a tap.
pub fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let page = [HOME, TIMELINE, PROJECTS].into_iter().zip('1'..).find(|(_, digit)| event.is_command(*digit));
    if let Some((page, _)) = page {
        s.clear(tx);
        s.go(page, tx);
    } else if event.is_command('f') {
        s.clear(tx);
        match s.pile.last().map(|leaf| &leaf.page) {
            Some(Page::Chat(_)) => _ = s.reader.find.get_or_insert_default(),
            None if s.search.is_none() => s.look_for(true),
            _ => return false,
        }
    } else if event.is_command('w') {
        tx.close_window();
    } else {
        return false;
    }
    true
}
