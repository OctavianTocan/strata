//! Goes to a part of the app, for a picture of it: `STRATA_SHOW="timeline open=2 scroll=400"`. Only on a computer.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{TextEdit, Tx};

use crate::search::{Order, What};
use crate::side::{LIST, Shelf};
use crate::state::{Detail, HOME, LISTS, PROJECTS, Page, Sheet, State, TIMELINE};

static LEFT: LazyLock<Mutex<VecDeque<String>>> = LazyLock::new(|| {
    let words = std::env::var("STRATA_SHOW").unwrap_or_default();
    Mutex::new(words.split(' ').filter(|word| !word.is_empty()).map(String::from).collect())
});

/// Does the next step. Each one gets a moment to come to rest.
pub fn next(s: &mut State, tx: &mut Tx) -> bool {
    let Some(record) = s.record.clone() else { return false };
    let Some(step) = LEFT.lock().unwrap().pop_front() else { return false };
    let (what, number) = step.split_once('=').unwrap_or((&step, "0"));
    let number: usize = number.parse().unwrap_or(0);
    let mut pieces = record.pieces.clone();
    pieces.sort_by_key(|piece| Reverse(piece.end));
    let project = record.projects.get(number).map(|project| project.key.clone()).unwrap_or_default();
    match what {
        "home" => s.go(HOME, tx),
        "timeline" => s.go(TIMELINE, tx),
        "projects" => s.go(PROJECTS, tx),
        "side" => s.shelve(true, tx),
        "seek" => s.seek = Some(TextEdit::new("the")),
        "days" => s.unfold(tx),
        "day" => record.days.get(number).into_iter().for_each(|day| s.jump(day.day, tx)),
        "new" => s.ask(Sheet::New, ""),
        "goal" => s.ask(Sheet::Goal, ""),
        "words" => s.ask(Sheet::Words, ""),
        "fresh" => s.ask(Sheet::Fresh, ""),
        "met" => s.met(tx),
        "meet" => {
            use crate::meet::Step::*;
            s.meet("strata://pair?id=sample&relay=https://example.org&token=sample&name=Laptop&code=sample", false);
            if let Some(meeting) = &mut s.meeting {
                meeting.step = [Offered, Going, Used, Silent][number % 4];
            }
        }
        "change" => s.ask(Sheet::Change(project.to_string()), ""),
        "name" => {
            s.words = rune::TextEdit::new(&record.projects[number].name);
            s.detail = Some(Detail::Name);
        }
        "looks" => s.detail = Some(Detail::Looks),
        "others" => s.detail = Some(Detail::Others),
        "computers" => s.show(Page::Computers),
        "project" => s.show(Page::Project(project.to_string())),
        "piece" => s.show(Page::Piece(pieces[number].id.to_string())),
        "chat" => {
            let record = s.record.clone().unwrap_or_default();
            if let Some((entry, key)) = record.steps.iter().filter_map(|entry| Some((entry, crate::chat::of(entry)?))).nth(number) {
                if let Some(said) = std::env::var("STRATA_CHAT").ok().and_then(|file| std::fs::read(file).ok()) {
                    s.chats.insert(key.to_string(), crate::chat::heard(crate::chat::Chat::read(&said)));
                }
                s.read(entry);
            }
        }
        "steps" => s.steps(number),
        "step" => {
            if let Some(id) = s.first_step() {
                s.step(&id);
            }
        }
        "more" => s.reader.menu = true,
        "hold" => s.reader.held = Some((number, 420.0)),
        "outline" => {
            if let Some((_, key)) = s.reading() {
                s.ask(crate::state::Sheet::Outline(key), "");
            }
        }
        "tasks" => {
            if let Some((host, key)) = s.reading() {
                s.ask(crate::state::Sheet::Tasks(host, key), "");
            }
        }
        "look" => {
            let words = TextEdit::new(["the", "a", "chat", "file"][number % 4]);
            let mut find = crate::chat::Find::default();
            find.words = words;
            s.reader.find = Some(find);
        }
        "end" => tx.scroll_to_bottom(crate::chat::LIST),
        "open" => s.turn(&pieces[number].line),
        "trip" => s.travel(&pieces[number], tx),
        "twig" => {
            // The pieces of work on a project's page.
            if let Some(piece) = record.pieces.iter().filter(|piece| piece.project.as_ref().is_some_and(|of| of.key == project)).nth(number) {
                s.turn(&format!("p{}", piece.id));
            }
        }
        "pick" => s.pick(&project, tx),
        "search" => s.look_for(true),
        "find" => s.search = Some(TextEdit::new(["re", "app", "the", "fix"][number % 4])),
        "filter" => s.menu = !s.menu,
        "chats" => s.sieves[s.tab].what = What::Chats,
        "time" => s.sieves[s.tab].order = Order::Time,
        "scroll" if s.reading().is_some() => tx.scroll_to(crate::chat::LIST, 0.0, number as f32),
        "scroll" => tx.scroll_to(if s.side == Shelf::Open { LIST } else { LISTS[s.tab] }, 0.0, number as f32),
        _ => log::warn!("nothing is called {what}"),
    }
    tx.animated();
    tx.wake_after(Duration::from_millis(500));
    true
}
