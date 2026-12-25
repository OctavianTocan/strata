//! The conversation an entry was made from, to read on the phone.

use std::cmp::Reverse;
use std::sync::Arc;

use rune::{Color, El, EnterKeyHint, GrowthSpec, Icon, ScrollPos, TextEdit, Transition, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::base::base;
use crate::feel::{Feel, label, loader, quiet, round, swift};
use crate::frame::{LOOSE, Room, blank, column, flat, layer, paper, rim};
use crate::icons;
use crate::look::{self, Ai, Look};
use crate::record::Record;
use crate::state::{Detail, Page, Sheet, State};
use crate::store::Entry;
use crate::tasks::Listing;
use crate::written::{Marks, boxed, places, plain, runs, typed, written};

pub const LIST: &str = "chat";
const UNREAD: &str = "This chat can't be read right now.";

/// One line of the page.
pub enum Row {
    Person { at: i64, text: String, pictures: u64 },
    Ai { at: i64, text: String },
    /// What was done between two messages, folded into one line.
    Steps(Vec<Step>),
    /// Something the program itself had to say.
    Note { text: String, bad: bool },
}

pub struct Step {
    pub id: String,
    pub kind: String,
    /// Empty as long as the computer has not been asked for it.
    pub title: String,
    pub bad: bool,
}

pub struct Chat {
    pub name: String,
    pub rows: Vec<Row>,
}

/// What a computer has said, as far as it has said anything.
pub enum Heard<T> {
    Waiting,
    Here(Arc<T>),
    Not(&'static str),
}

/// What has come from a computer and waits for the screen.
pub enum Told {
    Chat(String, Heard<Chat>),
    Titles(Vec<Step>),
    Boxes(String, Heard<Vec<(String, String)>>),
    /// What became of the wish for a list of tasks, by the computer and the conversation.
    Listed(String, Listing),
}

enum Ask {
    All,
    Titles(Vec<String>),
    Step(String),
    Tasks,
}

/// What is going on on the page of a conversation.
#[derive(Default)]
pub struct Reader {
    pub menu: bool,
    /// Whether there is more below.
    pub below: bool,
    /// The step that is open in the sheet.
    pub step: String,
    /// The first line that can be seen, where the page last stood, and whether it is on its way up.
    first: usize,
    at: f32,
    up: bool,
    pub find: Option<Find>,
    /// The message a finger rested on, and how far down the window that was.
    pub held: Option<(usize, f32)>,
}

/// Words looked for on the page.
#[derive(Default)]
pub struct Find {
    pub words: TextEdit,
    /// The words the places belong to.
    sought: String,
    /// Every place: its row, and the how manyth it is there.
    places: Vec<(usize, usize)>,
    at: usize,
}

impl Reader {
    /// Puts away what lies over the page. Says whether there was anything.
    pub fn shut(&mut self) -> bool {
        (std::mem::take(&mut self.menu) | self.held.take().is_some()) || self.find.take().is_some()
    }

    /// What has to be marked in a row.
    fn marks(&self, i: usize) -> Marks {
        let Some(find) = &self.find else { return Marks::default() };
        let now = find.places.get(find.at).filter(|(row, _)| *row == i).map(|(_, n)| *n);
        Marks::new(&find.sought, now)
    }
}

/// Under which name the computer finds the conversation of an entry, if there was one.
pub fn of(entry: &Entry) -> Option<&str> {
    let key = entry.id.rsplitn(3, ':').nth(2)?;
    (key.contains(':') && !key.starts_with("screen:")).then_some(key)
}

pub fn heard<T>(said: Result<T, &'static str>) -> Heard<T> {
    said.map_or_else(Heard::Not, |said| Heard::Here(Arc::new(said)))
}

impl Step {
    fn read(v: &Value) -> Self {
        let word = |key: &str| v[key].as_str().unwrap_or_default().to_string();
        Self { id: word("id"), kind: word("kind"), title: word("title").replace('`', ""), bad: v["bad"] == true }
    }

    fn name(&self) -> String {
        if self.title.is_empty() { look::capital(&phrase(&self.kind, 1)).to_string() } else { self.title.clone() }
    }
}

impl Chat {
    /// Reads what the computer said, or tells why there is nothing to read.
    pub fn read(said: &[u8]) -> Result<Self, &'static str> {
        let v: Value = serde_json::from_slice(said).map_err(|_| UNREAD)?;
        if v["gone"] == true {
            return Err("This chat no longer exists on the computer.");
        }
        let mut rows: Vec<Row> = Vec::new();
        for part in v["parts"].as_array().ok_or(UNREAD)? {
            let (at, text) = (part["at"].as_i64().unwrap_or(0), part["text"].as_str().unwrap_or_default().to_string());
            let step = Step::read(part);
            match (step.kind.as_str(), rows.last_mut()) {
                ("person", _) => rows.push(Row::Person { at, text, pictures: part["pictures"].as_u64().unwrap_or(0) }),
                ("ai", _) => rows.push(Row::Ai { at, text }),
                ("note", _) => {
                    // The same note often comes several times in a row.
                    let again = rows.iter().rev().take(2).any(|row| matches!(row, Row::Note { text, .. } if *text == step.title));
                    if !again {
                        rows.push(Row::Note { text: step.title, bad: step.bad });
                    }
                }
                (_, Some(Row::Steps(steps))) => steps.push(step),
                _ => rows.push(Row::Steps(vec![step])),
            }
        }
        Ok(Self { name: v["name"].as_str().unwrap_or_default().to_string(), rows })
    }

    /// When and what was said in a row.
    fn said(&self, i: usize) -> Option<(i64, &str)> {
        match self.rows.get(i)? {
            Row::Person { at, text, .. } | Row::Ai { at, text } if !text.is_empty() => Some((*at, text)),
            _ => None,
        }
    }

    /// All that was said, as text.
    fn whole(&self) -> String {
        let said = |row: &Row| match row {
            Row::Person { text, .. } => Some(format!("**You:** {text}")),
            Row::Ai { text, .. } => Some(text.clone()),
            _ => None,
        };
        self.rows.iter().filter_map(said).collect::<Vec<_>>().join("\n\n")
    }

    /// The first message at or after a time: where the page opens.
    pub fn row_at(&self, time: i64) -> usize {
        let said = |row: &Row| matches!(row, Row::Person { at, .. } | Row::Ai { at, .. } if *at >= time);
        self.rows.iter().position(said).unwrap_or(self.rows.len().saturating_sub(1))
    }
}

fn titles(said: &[u8]) -> Vec<Step> {
    let v: Value = serde_json::from_slice(said).unwrap_or_default();
    v["steps"].as_array().into_iter().flatten().map(Step::read).collect()
}

fn boxes(said: &[u8]) -> Result<Vec<(String, String)>, &'static str> {
    let v: Value = serde_json::from_slice(said).map_err(|_| UNREAD)?;
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(v["boxes"].as_array().ok_or(UNREAD)?.iter().map(|one| (word(&one[0]), word(&one[1]))).collect())
}

/// Asks a computer and leaves what it says for the screen.
fn send(host: String, key: String, ask: Ask) {
    let base = base();
    base.run.spawn(async move {
        let question = match &ask {
            Ask::All => json!({ "chat": key }),
            Ask::Titles(ids) => json!({ "chat": key, "steps": ids }),
            Ask::Step(id) => json!({ "chat": key, "step": id }),
            Ask::Tasks => json!({ "list": key }),
        };
        let said = base.link.ask(&host, &question).await.map_err(|error| {
            log::warn!("asking about a chat: {error:#}");
            "This computer can't be reached right now."
        });
        base.tell(match ask {
            Ask::All => Told::Chat(key, heard(said.and_then(|said| Chat::read(&said)))),
            Ask::Titles(_) => Told::Titles(said.map(|said| titles(&said)).unwrap_or_default()),
            Ask::Step(id) => Told::Boxes(id, heard(said.and_then(|said| boxes(&said)))),
            Ask::Tasks => {
                let listed = said.map(|said| serde_json::from_slice::<Value>(&said).is_ok_and(|v| v["listed"] == true));
                Told::Listed(format!("{host}{key}"), listed.map_or(Listing::Away, |yes| if yes { Listing::Nothing } else { Listing::Later }))
            }
        });
    });
}

impl State {
    /// Opens the conversation an entry was made from.
    pub fn read(&mut self, entry: &Entry) {
        let Some(key) = of(entry) else { return };
        if !matches!(self.chats.get(key), Some(Heard::Waiting | Heard::Here(_))) {
            let old = self.lines.connected.contains(&entry.host) && !self.lines.chats.contains(&entry.host);
            let heard = if old { Heard::Not("Update Strata on this computer to read its chats.") } else { Heard::Waiting };
            self.chats.insert(key.to_string(), heard);
            if !old {
                send(entry.host.to_string(), key.to_string(), Ask::All);
            }
        }
        self.reader = Reader::default();
        self.show(Page::Chat(entry.id.to_string()));
    }

    /// Takes in what computers have said since the last time.
    pub fn told(&mut self) -> bool {
        let told = base().told();
        let new = !told.is_empty();
        for told in told {
            match told {
                Told::Chat(key, heard) => drop(self.chats.insert(key, heard)),
                Told::Titles(steps) => self.titles.extend(steps.into_iter().map(|step| (step.id.clone(), step))),
                Told::Boxes(id, heard) => drop(self.boxes.insert(id, heard)),
                Told::Listed(chat, listing) => drop(self.listing.insert(chat, listing)),
            }
        }
        new
    }

    /// Asks a computer to list what was asked for in a conversation. The list itself comes with everything else that is new.
    pub fn list(&mut self, host: &str, key: &str) {
        let chat = format!("{host}{key}");
        if !matches!(self.listing.get(&chat), Some(Listing::Reading | Listing::Nothing)) {
            self.listing.insert(chat, Listing::Reading);
            send(host.to_string(), key.to_string(), Ask::Tasks);
        }
    }

    /// The computer and the conversation of the page that is open.
    pub fn reading(&self) -> Option<(String, String)> {
        let Page::Chat(id) = &self.pile.last()?.page else { return None };
        let entry = self.record.as_ref()?.steps.iter().find(|entry| *entry.id == **id)?;
        Some((entry.host.to_string(), of(entry)?.to_string()))
    }

    /// Opens what was done between two messages, and asks what the steps were about.
    pub fn steps(&mut self, i: usize) {
        let Some((host, key)) = self.reading() else { return };
        let Some(Heard::Here(chat)) = self.chats.get(&key) else { return };
        let Some(Row::Steps(steps)) = chat.rows.get(i) else { return };
        let unknown: Vec<String> = steps.iter().filter(|step| step.title.is_empty() && !self.titles.contains_key(&step.id)).map(|step| step.id.clone()).collect();
        if !unknown.is_empty() {
            send(host, key.clone(), Ask::Titles(unknown));
        }
        self.ask(Sheet::Steps(key, i), "");
    }

    /// Looks for the words on the page once they have changed.
    pub fn finds(&mut self, tx: &mut Tx) -> bool {
        if self.reader.find.is_none() {
            return false;
        }
        let Some((_, key)) = self.reading() else { return false };
        let (Some(Heard::Here(chat)), Some(find)) = (self.chats.get(&key), &mut self.reader.find) else { return false };
        if find.words.text == find.sought {
            return false;
        }
        find.sought = find.words.text.clone();
        let words = find.sought.trim().to_lowercase();
        let many = |row: &Row| match row {
            Row::Person { text, .. } => places(text, &words).len(),
            Row::Ai { text, .. } => places(&plain(text), &words).len(),
            _ => 0,
        };
        find.places = chat.rows.iter().enumerate().flat_map(|(i, row)| (0..many(row)).map(move |n| (i, n))).collect();
        find.at = find.places.iter().position(|(i, _)| *i >= self.reader.first).unwrap_or(find.places.len().saturating_sub(1));
        self.next_place(0, tx);
        true
    }

    /// Goes to the next place where the words stand, or to the one before.
    fn next_place(&mut self, way: isize, tx: &mut Tx) {
        let Some(find) = self.reader.find.as_mut().filter(|find| !find.places.is_empty()) else { return };
        find.at = (find.at as isize + way).rem_euclid(find.places.len() as isize) as usize;
        let (i, _) = find.places[find.at];
        tx.scroll_key_to(format!("message {i}"), 0.0);
    }

    /// The steps behind one folded line.
    fn taken(&self, key: &str, i: usize) -> Option<&Vec<Step>> {
        let Heard::Here(chat) = self.chats.get(key)? else { return None };
        if let Row::Steps(steps) = chat.rows.get(i)? { Some(steps) } else { None }
    }

    /// For pictures only: the first step in the open sheet.
    #[cfg(not(target_os = "android"))]
    pub fn first_step(&self) -> Option<String> {
        let Some(Sheet::Steps(key, i)) = &self.sheet else { return None };
        Some(self.taken(key, *i)?.first()?.id.clone())
    }

    /// Opens one step.
    pub fn step(&mut self, id: &str) {
        let Some((host, key)) = self.reading() else { return };
        if !matches!(self.boxes.get(id), Some(Heard::Waiting | Heard::Here(_))) {
            self.boxes.insert(id.to_string(), Heard::Waiting);
            send(host, key, Ask::Step(id.to_string()));
        }
        self.reader.step = id.to_string();
        self.detail = Some(Detail::Step);
    }
}

fn phrase(kind: &str, many: usize) -> String {
    match (kind, many) {
        ("run", 1) => "ran a command".to_string(),
        ("run", _) => format!("ran {many} commands"),
        ("read", 1) => "read a file".to_string(),
        ("read", _) => format!("read {many} files"),
        ("edit", 1) => "edited a file".to_string(),
        ("edit", _) => format!("made {many} edits"),
        ("search", 1) => "searched the files".to_string(),
        ("search", _) => format!("searched the files {many} times"),
        ("web", _) => "searched the web".to_string(),
        ("agent", 1) => "asked another agent".to_string(),
        ("agent", _) => format!("asked {many} other agents"),
        ("think", _) => "thought about it".to_string(),
        (_, 1) => "used a tool".to_string(),
        _ => format!("used {many} tools"),
    }
}

/// What was done between two messages, in a few words.
pub fn brief(steps: &[Step]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for step in steps {
        match counts.iter_mut().find(|(kind, _)| *kind == step.kind) {
            Some((_, many)) => *many += 1,
            None => counts.push((&step.kind, 1)),
        }
    }
    if counts.len() > 1 {
        counts.retain(|(kind, _)| *kind != "think");
    }
    counts.sort_by_key(|(_, many)| Reverse(*many));
    let said: Vec<_> = counts.iter().take(2).map(|(kind, many)| phrase(kind, *many)).collect();
    let failed = steps.iter().filter(|step| step.bad).count();
    let failed = if failed > 0 { format!(" ({failed} failed)") } else { String::new() };
    format!("{}{failed}", look::capital(&said.join(", ")))
}

fn picture(kind: &str) -> &'static Icon {
    match kind {
        "run" => &icons::TERMINAL,
        "read" => &icons::MENU_BOOK,
        "edit" => &icons::EDIT_NOTE,
        "search" => &icons::SEARCH,
        "web" => &icons::LANGUAGE,
        "agent" => &icons::GROUP,
        "think" => &icons::LIGHTBULB,
        _ => &icons::EXTENSION,
    }
}

/// The page of a conversation, only to read.
pub fn reader(s: &State, look: &'static Look, room: Room, record: &Record, id: &str) -> Option<El> {
    let entry = record.steps.iter().find(|entry| *entry.id == *id)?;
    let key = of(entry)?;
    let back = round(s, look, "back", "Back", &icons::ARROW_BACK, false).pin(Some(room.side), Some(room.top + 6.0), None, None).on_press(|s: &mut State, tx: &mut Tx| {
        s.back(tx);
    });
    let named = |name: &str| {
        let name = text(name).font(look::SHEET).color(look.ink).nowrap().truncate();
        el().key("name").pin(Some(room.side + 56.0), Some(room.top + 16.0), Some(room.side + 56.0), None).child(name).transition(Transition::opacity()).transition_motion(swift(0.2), swift(0.15))
    };
    let page = paper(look, room);
    let chat = match s.chats.get(key) {
        Some(Heard::Here(chat)) => chat,
        Some(Heard::Not(why)) => return Some(page.child(blank(look, room, quiet(*why, look).wrap())).child(named(&entry.title)).child(back)),
        _ => return Some(page.child(blank(look, room, loader(s, look, 48.0))).child(back)),
    };
    let down = s.reader.below.then(|| {
        round(s, look, "down", "To the end", &icons::ARROW_DOWNWARD, false)
            .pin(Some(room.width / 2.0 - 22.0), None, None, Some(room.foot() - 8.0))
            .transition(Transition::scale(0.6).combined(Transition::opacity()))
            .transition_motion(swift(0.2), swift(0.15))
            .on_press(|_: &mut State, tx: &mut Tx| tx.scroll_to_bottom(LIST))
    });
    let card = s.reader.held.and_then(|(i, y)| held(look, room, chat, i, y));
    let page = page.child(flat(look, room, LOOSE)).child(messages(look, room, chat, entry.start)).children(rim(look, room)).children(down).child(back).children(card.into_iter().flatten());
    if let Some(find) = &s.reader.find {
        return Some(page.child(field(look, room, find)));
    }
    let more = round(s, look, "more", "More", &icons::MORE_VERT, s.reader.menu)
        .pin(None, Some(room.top + 6.0), Some(room.side), None)
        .on_press(|s: &mut State, _: &mut Tx| s.reader.menu = !s.reader.menu);
    let name = if chat.name.is_empty() { &*entry.title } else { &*chat.name };
    let page = page.child(named(name)).children(earlier(s, look, room, chat));
    Some(if s.reader.menu { page.children(menu(look, room, key, name, chat)).child(more) } else { page.child(more) })
}

/// What can be done with the conversation, on a card below the round button, and the way to put it away.
fn menu(look: &'static Look, room: Room, key: &str, name: &str, chat: &Arc<Chat>) -> [El; 2] {
    let (key, chat) = (key.to_string(), chat.clone());
    let name = text(name).font(look::LABEL).color(look.soft).w_full().nowrap().truncate();
    let card = col()
        .key("card")
        .role("menu")
        .hit()
        .pin(None, Some(room.top + 58.0), Some(room.side), None)
        .w(236.0)
        .py(5.0)
        .radius(27.0)
        .fill(look.card)
        .afloat(look)
        .transition(Transition::scale(0.92).combined(Transition::opacity()))
        .transition_motion(swift(0.15), swift(0.12))
        .child(el().w_full().px(17.0).pt(10.0).pb(6.0).child(name))
        .child(choice(look, "Conversation outline", &icons::OUTLINE, move |s, _| s.ask(Sheet::Outline(key.clone()), "")))
        .child(choice(look, "Find in chat", &icons::SEARCH, |s, _| s.reader.find = Some(Find::default())))
        .child(choice(look, "Copy the chat", &icons::COPY, move |_, tx| tx.copy(chat.whole())));
    [layer().key("card away").hit().on_press(|s: &mut State, _: &mut Tx| s.reader.menu = false), card]
}

/// A message that can be held to copy it or some of its words.
fn holding(s: &State, look: &'static Look, room: Room, chat: &Chat, i: usize) -> El {
    let row = message(s, look, room, chat, i);
    if chat.said(i).is_none() {
        return row;
    }
    row.on_long_press(move |s: &mut State, event, tx: &mut Tx| {
        tx.haptic(rune::Haptic::Impact(rune::ImpactStrength::Medium));
        s.reader.held = Some((i, event.window_y));
    })
}

/// What can be done with one message, on a card where the finger is.
fn held(look: &'static Look, room: Room, chat: &Chat, i: usize, y: f32) -> Option<[El; 2]> {
    let (at, said) = chat.said(i)?;
    let (copy, select) = (said.to_string(), said.to_string());
    let person = matches!(chat.rows[i], Row::Person { .. });
    let (left, right) = if person { (None, Some(room.side)) } else { (Some(room.side), None) };
    let least = room.top + 62.0;
    let top = y.clamp(least, (room.height - room.below - 170.0).max(least));
    let card = col()
        .key(format!("message card {i}"))
        .role("menu")
        .hit()
        .pin(left, Some(top), right, None)
        .w(212.0)
        .py(5.0)
        .radius(27.0)
        .fill(look.card)
        .afloat(look)
        .transition(Transition::scale(0.92).combined(Transition::opacity()))
        .transition_motion(swift(0.15), swift(0.12))
        .child(text(look::clock(at)).font(look::LABEL).color(look.soft).px(17.0).pt(10.0).pb(9.0))
        .child(ruled(look))
        .child(choice(look, "Copy message", &icons::COPY, move |_, tx| tx.copy(copy.clone())))
        .child(choice(look, "Select text", &icons::EDIT_NOTE, move |s, _| s.ask(Sheet::Said(select.clone()), "")));
    Some([layer().key("message away").hit().on_press(|s: &mut State, _: &mut Tx| s.reader.held = None), card])
}

/// One message as text in which words can be picked out.
pub fn picking(look: &'static Look, said: &str) -> El {
    let said = text(plain(said).trim().to_string()).font(look::SAID).color(look.ink).w_full().wrap().selectable(true).selection_color(look.primary.alpha(0.28));
    col().w_full().px(20.0).pb(24.0).child(said)
}

/// The thin line below the first words of a card.
fn ruled(look: &'static Look) -> El {
    el().w_full().px(17.0).pb(4.0).child(el().w_full().h(1.0).fill(look.hairline))
}

fn choice(look: &'static Look, words: &'static str, picture: &'static Icon, act: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    row()
        .key(words)
        .role("menuitem")
        .label(words)
        .h(48.0)
        .mx(5.0)
        .px(12.0)
        .gap(9.0)
        .center_y()
        .radius(24.0)
        .ink(look.ink, 48.0)
        .child(icon(picture, 20.0).color(look.ink))
        .child(text(words).font(look::BODY_LARGE).color(look.ink).nowrap())
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.reader.menu = false;
            s.reader.held = None;
            act(s, tx);
        })
}

/// The way back to what was asked before, as long as the page moves up.
fn earlier(s: &State, look: &'static Look, room: Room, chat: &Chat) -> Option<El> {
    let first = s.reader.first.min(chat.rows.len());
    let i = chat.rows[..first].iter().rposition(|row| matches!(row, Row::Person { .. })).filter(|_| s.reader.up)?;
    let pill = row()
        .key("earlier")
        .role("button")
        .label("Previous message")
        .h(44.0)
        .pl(14.0)
        .pr(18.0)
        .gap(8.0)
        .center_y()
        .radius(22.0)
        .fill(look.card)
        .afloat(look)
        .ink(look.ink, 44.0)
        .child(icon(&icons::ARROW_UPWARD, 20.0).color(look.ink))
        .child(text("Previous message").font(look::LABEL_LARGE).color(look.ink).nowrap())
        .on_press(move |_: &mut State, tx: &mut Tx| tx.scroll_key_to(format!("message {i}"), 0.0));
    let line = row().key("earlier line").pin(Some(0.0), Some(room.top + 62.0), Some(0.0), None).justify_center().child(pill);
    Some(line.transition(Transition::offset(0.0, -12.0).combined(Transition::opacity())).transition_motion(swift(0.2), swift(0.15)))
}

/// The field for words on this page, and how many places there are.
fn field(look: &'static Look, room: Room, find: &Find) -> El {
    let many = find.places.len();
    let button = |label: &'static str, picture: &'static Icon, turned: bool, able: bool| {
        el().key(label)
            .role("button")
            .label(label)
            .size(40.0, 44.0)
            .center()
            .radius(20.0)
            .ink(look.ink, 44.0)
            .child(icon(picture, 22.0).color(if able { look.ink } else { look.muted }).rotate(if turned { std::f32::consts::PI } else { 0.0 }))
    };
    let input = text_input(&find.words, look::BODY_LARGE)
        .key("find field")
        .label("Find in chat")
        .placeholder("Find in chat", look.soft)
        .color(look.ink)
        .caret_color(look.primary).selection_color(look.primary.alpha(0.28))
        .single_line()
        .enter_key_hint(EnterKeyHint::Search)
        .on_edit_opt(|s: &mut State| s.reader.find.as_mut().map(|find| &mut find.words))
        .on_submit(|s: &mut State, tx: &mut Tx| s.next_place(1, tx))
        .on_mount(|_: &mut State, tx: &mut Tx| tx.focus_when_shown("find field", false))
        .grow(1.0)
        .min_w(0.0);
    let count = (!find.sought.trim().is_empty()).then(|| text(format!("{}/{many}", if many > 0 { find.at + 1 } else { 0 })).font(look::BODY).color(look.soft).nowrap().px(4.0));
    row()
        .key("find")
        .pin(Some(room.side + 56.0), Some(room.top + 6.0), Some(room.side), None)
        .h(44.0)
        .pl(16.0)
        .pr(2.0)
        .center_y()
        .radius(22.0)
        .fill(look.fill)
        .child(input)
        .children(count)
        .child(button("Place before", &icons::KEYBOARD_ARROW_DOWN, true, many > 0).on_press(|s: &mut State, tx: &mut Tx| s.next_place(-1, tx)))
        .child(button("Next place", &icons::KEYBOARD_ARROW_DOWN, false, many > 0).on_press(|s: &mut State, tx: &mut Tx| s.next_place(1, tx)))
        .child(button("Close", &icons::CLOSE, false, true).on_press(|s: &mut State, _: &mut Tx| s.reader.find = None))
}

fn messages(look: &'static Look, room: Room, chat: &Arc<Chat>, start: i64) -> El {
    let (all, first, many) = (chat.clone(), chat.row_at(start), chat.rows.len());
    let rows = col()
        .w_full()
        .pb(room.below + 84.0)
        .virtual_rows::<State>(chat.rows.len(), 96.0, |_: &State, i: usize| format!("message {i}").into(), move |s: &State, i: usize| holding(s, look, room, &all, i))
        .growth(GrowthSpec::default())
        .on_visible_rows(move |s: &mut State, shown| {
            let seen = &mut s.reader;
            seen.first = shown.start;
            // As long as nobody has moved the page, only this tells that there is more further down.
            let more = seen.at == 0.0 && !seen.below && shown.end < many;
            seen.below |= more;
            seen.up || more
        });
    column(room, 0.0, rows)
        .key(LIST)
        .on_mount(move |_: &mut State, tx: &mut Tx| tx.scroll_key_to(format!("message {first}"), 0.0))
        .on_scroll_offset_state(|s: &mut State, at: ScrollPos, tx: &mut Tx| {
            s.brake.on(LIST, &at, tx);
            let (off, seen) = (at.offset[1], &mut s.reader);
            let (below, went) = (at.max[1] - off > 300.0, off - seen.at);
            let up = if went.abs() > 24.0 { went < 0.0 } else { seen.up };
            if went.abs() > 24.0 {
                seen.at = off;
            }
            if (seen.below, seen.up) == (below, up) {
                tx.live_only();
            }
            (seen.below, seen.up) = (below, up);
        })
}

/// What was asked and answered, one card each, to jump to.
pub fn outline(s: &State, look: &'static Look, record: &Record, key: &str) -> El {
    use crate::look::Dated as _;
    let Some(Heard::Here(chat)) = s.chats.get(key) else { return el() };
    let ai = record.steps.iter().find(|entry| of(entry) == Some(key)).and_then(|entry| look.ais(entry).into_iter().next());
    let ai = ai.unwrap_or(Ai { name: "Answer".into(), logo: &icons::FORUM, color: look.soft });
    let words = s.words.text.trim().to_lowercase();
    let has = |said: &str| !places(said, &words).is_empty();
    let shown = |i: &usize| match &chat.rows[*i] {
        Row::Person { text, .. } => words.is_empty() || has(text),
        // Of what was said on the way only the answer at the end counts, unless somebody looks for words.
        Row::Ai { .. } if words.is_empty() => !matches!(chat.rows.get(i + 1), Some(Row::Ai { .. } | Row::Steps(_))),
        Row::Ai { text, .. } => has(text),
        _ => false,
    };
    let shown: Vec<usize> = (0..chat.rows.len()).filter(shown).collect();
    let (all, many) = (chat.clone(), shown.len());
    let part = move |_: &State, n: usize| {
        let i = shown[n];
        let (who, picture, color, at, said, lines) = match &all.rows[i] {
            Row::Person { at, text, .. } => ("You", &icons::PERSON, look.soft, *at, own(text), 1),
            Row::Ai { at, text } => (&*ai.name, ai.logo, ai.color, *at, plain(text), 2),
            _ => return el(),
        };
        let said = said.split_whitespace().take(40).collect::<Vec<_>>().join(" ");
        let when = format!("{}, {}", look::clock(at), crate::record::day_of(at).brief());
        let words = col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .gap(2.0)
            .child(text(who).font(look::BODY).color(look.soft))
            .child(text(said).font(look::BODY_LARGE).color(look.ink).w_full().max_lines(lines).wrap())
            .child(text(when).font(look::BODY_SMALL).color(look.soft));
        row()
            .role("button")
            .label(who)
            .w_full()
            .mb(2.0)
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .corners(crate::feel::part(n, many, 20.0))
            .fill(look.card)
            .ink(look.ink, 76.0)
            .child(el().size(28.0, 28.0).center().radius(14.0).fill(look.fill).child(icon(picture, 18.0).color(color)))
            .child(words)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.shut(tx);
                tx.scroll_key_to(format!("message {i}"), 0.0);
            })
    };
    col().w_full().px(16.0).pb(24.0).virtual_rows::<State>(many, 78.0, |_: &State, n: usize| format!("part {n}").into(), part).growth(GrowthSpec::default())
}

/// What somebody wrote themselves, or what they quoted when there's nothing else.
fn own(said: &str) -> String {
    let (quotes, own): (Vec<_>, Vec<_>) = runs(said).into_iter().partition(|(quote, _)| *quote);
    let all = if own.is_empty() { quotes } else { own };
    all.into_iter().map(|(_, words)| words).collect::<Vec<_>>().join(" ")
}

/// One message, or the line for what was done between two of them.
fn message(s: &State, look: &'static Look, room: Room, chat: &Chat, i: usize) -> El {
    let marks = s.reader.marks(i);
    let all = col().w_full().px(room.side + 4.0);
    match &chat.rows[i] {
        Row::Person { text: said, pictures, .. } => {
            let most = room.width - 2.0 * room.side - 76.0;
            let (words, wide) = typed(look, said, &marks, most);
            let bubble = col().w(wide + 32.0).px(16.0).py(12.0).radius(24.0).fill(look.pale).child(words);
            let with = (*pictures > 0).then(|| label(if *pictures == 1 { "1 picture".to_string() } else { format!("{pictures} pictures") }, look));
            all.items_end().gap(6.0).pt(18.0).pb(10.0).child(bubble).children(with)
        }
        Row::Ai { text: said, .. } => {
            let copied = said.clone();
            // Only the last words of an answer can be copied, like in Claude's app.
            let last = !matches!(chat.rows.get(i + 1), Some(Row::Ai { .. } | Row::Steps(_)));
            let copy = last.then(|| {
                el().role("button")
                    .label("Copy")
                    .size(44.0, 44.0)
                    .ml(-13.0)
                    .center()
                    .radius(22.0)
                    .ink(look.ink, 44.0)
                    .child(icon(&icons::COPY, 18.0).color(look.soft))
                    .on_press(move |_: &mut State, tx: &mut Tx| tx.copy(copied.clone()))
            });
            all.pt(4.0).pb(8.0).child(written(look, said, &marks)).children(copy)
        }
        Row::Steps(steps) => {
            let words = brief(steps);
            let kind = steps.iter().map(|step| step.kind.as_str()).find(|kind| *kind != "think").unwrap_or("think");
            let line = row()
                .key(format!("steps {i}"))
                .role("button")
                .label(&words)
                .h(44.0)
                .gap(10.0)
                .center_y()
                .radius(12.0)
                .ink(look.ink, 44.0)
                .child(icon(picture(kind), 20.0).color(look.soft))
                .child(text(&words).font(look::BODY_LARGE).color(look.soft).nowrap().truncate().shrink().min_w(0.0))
                .child(icon(&icons::CHEVRON_RIGHT, 20.0).color(look.soft))
                .on_press(move |s: &mut State, _: &mut Tx| s.steps(i));
            all.child(line)
        }
        Row::Note { text: said, bad } => {
            let line = || el().grow(1.0).h(1.0).fill(look.hairline);
            let said = text(said).font(look::LABEL).color(if *bad { look.error } else { look.soft }).max_w(room.width - 120.0).wrap();
            all.py(12.0).child(row().w_full().gap(12.0).center_y().child(line()).child(said).child(line()))
        }
    }
}

/// What was done between two messages, one under the other, for the bottom sheet.
pub fn steps(s: &State, look: &'static Look, key: &str, i: usize) -> Option<(String, El)> {
    let steps = s.taken(key, i)?;
    let mut all = col().w_full().px(8.0).pb(16.0);
    for (n, step) in steps.iter().enumerate() {
        let step = s.titles.get(&step.id).unwrap_or(step);
        let (name, id) = (step.name(), step.id.clone());
        let line = |on: bool| el().w(1.0).fill(if on { look.line } else { Color::TRANSPARENT });
        let rail = col().w(24.0).self_stretch().items_center().gap(4.0).child(line(n > 0).h(12.0)).child(icon(picture(&step.kind), 20.0).color(look.soft)).child(line(n + 1 < steps.len()).grow(1.0));
        all = all.child(
            row()
                .key(format!("step {n}"))
                .role("button")
                .label(&name)
                .w_full()
                .min_h(52.0)
                .px(12.0)
                .gap(14.0)
                .radius(16.0)
                .ink(look.ink, 52.0)
                .child(rail)
                .child(text(&name).font(look::TITLE).color(look.ink).max_lines(2).wrap().grow(1.0).shrink().min_w(0.0).py(14.0))
                .children(step.bad.then(|| icon(&icons::WARNING, 20.0).color(look.error).self_center()))
                .child(icon(&icons::CHEVRON_RIGHT, 20.0).color(look.soft).self_center())
                .on_press(move |s: &mut State, _: &mut Tx| s.step(&id)),
        );
    }
    Some((brief(steps), all))
}

/// What one step was given and what it gave back.
pub fn step(s: &State, look: &'static Look, key: &str, i: usize) -> Option<(String, El)> {
    let step = s.titles.get(&s.reader.step).or_else(|| s.taken(key, i)?.iter().find(|step| step.id == s.reader.step))?;
    let (ended, color) = if step.bad { ("Failed", look.error) } else { ("Completed", look.soft) };
    let all = col().w_full().px(20.0).pb(24.0).gap(16.0).child(text(ended).font(look::BODY).color(color).w_full().align(rune::Align::Center));
    let all = match s.boxes.get(&s.reader.step) {
        Some(Heard::Here(boxes)) => all.children(boxes.iter().map(|(name, said)| if name.is_empty() { written(look, said, &Marks::default()) } else { boxed(look, name, said, &Marks::default()) }).collect::<Vec<_>>()),
        Some(Heard::Not(why)) => all.child(quiet(*why, look).wrap()),
        _ => all.child(row().w_full().h(120.0).center().child(loader(s, look, 40.0))),
    };
    Some((step.name(), all))
}
