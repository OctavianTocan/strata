//! What was asked for in a conversation, and how far it got.

use std::f32::consts::TAU;
use std::sync::Arc;

use rune::{Align, El, Tx, col, el, icon, row, text};

use crate::chat::{self, Heard};
use crate::dock;
use crate::feel::{Feel, MOVE, MOVE_FAST, Press, loader, part, swap};
use crate::frame::Room;
use crate::icons;
use crate::look::{self, Dated as _, Look};
use crate::record::{Record, day_of};
use crate::state::{Page, Sheet, State};
use crate::store::{Entry, Task};

/// How many tasks a step shows on the timeline before it only counts the rest.
const MOST: usize = 4;

/// What became of the wish for a list.
#[derive(Clone, Copy, PartialEq)]
pub enum Listing {
    Reading,
    /// The computer read the conversation, and nobody asked for anything in it.
    Nothing,
    /// The computer knows of the wish and gets to it when it can.
    Later,
    Away,
}

/// How many tasks there are, and how many of them are done. What was let go doesn't count.
fn count(tasks: &[Arc<Task>]) -> (usize, usize) {
    (tasks.iter().filter(|task| task.done()).count(), tasks.iter().filter(|task| task.done() || task.open()).count())
}

/// How far everything got, in words.
pub fn told(tasks: &[Arc<Task>]) -> String {
    match count(tasks) {
        (1, 1) => "Done".into(),
        (done, many) if done == many => format!("All {many} done"),
        (done, many) => format!("{done} of {many} done"),
    }
}

/// A ring that closes the more is done.
fn ring(look: &Look, done: f32, size: f32) -> El {
    let (color, rest) = (look.primary, look.edge);
    el().size(size, size).shape_between_morph(
        [],
        done,
        MOVE,
        |from: &f32, to, part| from + (to - from) * part,
        move |_, now, shape| {
            let (middle, far) = (size / 2.0, size / 2.0 - 1.5);
            let arc = |to: f32| {
                let at = |i: i32| (TAU * to * i as f32 / 48.0).sin_cos();
                (0..=48).map(|i| [middle + far * at(i).0, middle - far * at(i).1]).collect::<Vec<_>>()
            };
            let shape = shape.stroke(arc(1.0), 3.0, rest);
            let now = now.copied().unwrap_or(done).clamp(0.0, 1.0);
            if now > 0.005 { shape.stroke(arc(now), 3.0, color) } else { shape }
        },
    )
}

/// Whether one task is done: a full circle with a tick, or an empty one.
pub fn tick(look: &Look, task: &Task, size: f32) -> El {
    let round = el().size(size, size).center().radius(size / 2.0);
    if task.done() {
        round.fill(look.primary).child(icon(&icons::CHECK, size * 0.7).color(look.on_primary))
    } else {
        round.border(if size > 20.0 { 2.0 } else { 1.5 }, look.muted)
    }
}

/// What the bottom bar says over a conversation: how far its tasks got. Where nobody made a list yet it asks for one.
pub fn face(s: &State, look: &'static Look, record: &Record) -> Option<El> {
    let Some(Page::Chat(id)) = s.pile.last().map(|leaf| &leaf.page) else { return None };
    let entry = record.steps.iter().find(|entry| *entry.id == **id)?;
    let key = chat::of(entry)?;
    let tasks = record.tasks(&entry.host, key);
    let (done, many) = count(tasks);
    let (picture, name, words) = if many > 0 {
        (ring(look, done as f32 / many as f32, 22.0), "ring", told(tasks))
    } else {
        let plain = || icon(&icons::CHECKLIST, 22.0).color(look.ink);
        match s.listing.get(&format!("{}{key}", entry.host)) {
            Some(Listing::Reading) => (loader(s, look, 24.0), "reading", "Reading the chat".into()),
            Some(Listing::Nothing) => (plain(), "nothing", "No tasks in this chat".into()),
            Some(Listing::Later) => (plain(), "later", "The tasks will follow".into()),
            Some(Listing::Away) => (plain(), "away", "The computer can’t be reached".into()),
            None if s.lines.tasks.contains(&entry.host) => (plain(), "list", "List the tasks".into()),
            None => return None,
        }
    };
    let (host, key) = (entry.host.clone(), key.to_string());
    let face = row()
        .touched("tasks")
        .role("button")
        .label(words.clone())
        .h(dock::HEIGHT)
        .pl(19.0)
        .pr(22.0)
        .gap(11.0)
        .center_y()
        .scale(if s.touch.on("tasks") { 0.94 } else { 1.0 })
        .scale_motion(MOVE_FAST)
        .child(swap(name, 0.0, picture))
        .child(text(words).font(look::LABEL_LARGE).color(look.ink).nowrap())
        .on_press(move |s: &mut State, _: &mut Tx| if many > 0 { s.ask(Sheet::Tasks(host.clone(), key.clone()), "") } else { s.list(&host, &key) });
    Some(face)
}

/// Everything that was asked for: first what waits, then what is done, the newest first, then what was let go.
pub fn list(s: &State, look: &'static Look, record: &Record, host: &str, key: &str) -> El {
    let tasks = record.tasks(host, key);
    let some = |fits: fn(&Task) -> bool| tasks.iter().filter(|task| fits(task)).cloned().collect::<Vec<_>>();
    let (open, mut done, gone) = (some(Task::open), some(Task::done), some(|task| !task.open() && !task.done()));
    done.sort_by_key(|task| std::cmp::Reverse(task.at));
    let mut all = col().w_full().px(16.0).pb(16.0).gap(14.0);
    for (name, tasks) in [("open", open), ("done", done), ("gone", gone)] {
        let many = tasks.len();
        if many > 0 {
            let rows = tasks.iter().enumerate().map(|(n, task)| line(s, look, task, key).corners(part(n, many, 20.0)));
            all = all.child(col().key(name).w_full().gap(2.0).children(rows));
        }
    }
    let copied = tasks.iter().filter(|task| task.done() || task.open()).map(|task| format!("- [{}] {}\n", if task.done() { "x" } else { " " }, task.text));
    let copied = copied.collect::<String>();
    let copy = row().key("copy").role("button").w_full().px(16.0).py(14.0).gap(14.0).center_y().radius(20.0).fill(look.card).ink(look.ink, 56.0);
    let copy = copy.child(icon(&icons::COPY, 24.0).color(look.soft)).child(text("Copy the list").font(look::BODY_LARGE).color(look.ink));
    all.child(copy.on_press(move |_: &mut State, tx: &mut Tx| tx.copy(copied.clone())))
}

/// One task. It leads to where it was asked for.
fn line(s: &State, look: &'static Look, task: &Arc<Task>, key: &str) -> El {
    let gone = !task.open() && !task.done();
    let (word, at) = if task.done() { ("Done", task.at) } else if gone { ("Dropped", task.at) } else { ("Asked", task.asked) };
    let when = format!("{word} {}, {}", look::clock(at), day_of(at).brief());
    let color = if gone { look.soft } else { look.ink };
    let said = text(task.text.clone()).font(look::BODY_LARGE).color(color).w_full().wrap();
    let said = if gone { said.strike(0, task.text.len(), None) } else { said };
    let words = col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(said).child(text(when).font(look::BODY_SMALL).color(look.soft));
    let there = match s.chats.get(key) {
        Some(Heard::Here(chat)) => Some(chat.row_at(task.asked)),
        _ => None,
    };
    let line = row().key(task.id.clone()).w_full().px(16.0).py(12.0).gap(14.0).fill(look.card);
    let line = line.child(if gone { el().size(24.0, 24.0) } else { tick(look, task, 24.0) }).child(words);
    line.role("button").ink(look.ink, 64.0).on_press(move |s: &mut State, tx: &mut Tx| {
        s.shut(tx);
        if let Some(i) = there {
            tx.scroll_key_to(format!("message {i}"), 0.0);
        }
    })
}

/// What got done in the time of an entry, and what was asked for in it and still waits.
pub fn ticks(look: &'static Look, record: &Record, entry: &Entry) -> Option<El> {
    let tasks = record.ticked(entry);
    if tasks.is_empty() {
        return None;
    }
    let shown = if tasks.len() > MOST + 1 { MOST } else { tasks.len() };
    let rows = tasks[..shown].iter().map(|task| {
        let words = text(task.text.clone()).font(look::BODY).color(look.ink).wrap().grow(1.0).flex_basis(0.0);
        row().w_full().items_start().gap(9.0).child(tick(look, task, 16.0).mt(2.0)).child(words)
    });
    let rest = (tasks.len() > shown).then(|| text(format!("{} more", tasks.len() - shown)).font(look::BODY).color(look.soft).pl(25.0).align(Align::Start));
    Some(col().w_full().gap(7.0).py(4.0).children(rows).children(rest))
}
