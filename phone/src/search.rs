//! Looking something up on the page one is on, and narrowing down what that page shows.

use std::borrow::Cow;
use std::sync::Arc;

use rune::text::measure;
use rune::{Color, El, EnterKeyHint, GrowthSpec, Icon, KeyboardDismissMode, Transition, Tx, col, el, icon, rich, row, text, text_input};

use crate::computers::face;
use crate::feel::{Feel, Press, about, label, quiet, round, swift};
use crate::find::Words;
use crate::frame::{Room, column, flat, layer, rim};
use crate::icons;
use crate::look::{self, Dated, Look, clock};
use crate::projects::{groups, lately};
use crate::record::{Day, Piece, Project, Record, day_of};
use crate::state::{HOME, PROJECTS, Page, State, TIMELINE};
use crate::store::Entry;

/// Where something was recorded.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum What {
    #[default]
    All,
    Chats,
    Screen,
}

/// Which project comes first.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Order {
    #[default]
    Latest,
    Time,
    Name,
}

/// What a page is narrowed down to.
#[derive(Clone, Default, PartialEq)]
pub struct Sieve {
    pub what: What,
    pub order: Order,
    pub host: Option<String>,
}

impl Sieve {
    /// Whether it holds anything back or changes the order.
    fn works(&self) -> bool {
        *self != Self::default()
    }

    /// Whether it leaves anything out.
    pub fn holds(&self) -> bool {
        self.what != What::default() || self.host.is_some()
    }

    pub fn lets(&self, look: &Look, step: &Entry) -> bool {
        let chat = || !look.ais(step).is_empty();
        let right = match self.what {
            What::All => true,
            What::Chats => chat(),
            What::Screen => !chat(),
        };
        right && self.host.as_ref().is_none_or(|host| step.host == *host)
    }

    pub fn has(&self, look: &Look, piece: &Piece) -> bool {
        piece.steps.iter().any(|step| self.lets(look, step))
    }

    /// The days with what gets through.
    pub fn days(&self, look: &Look, record: &Record) -> Arc<[Day]> {
        if self.what == What::All && self.host.is_none() {
            return record.days.clone();
        }
        let left = |pieces: &[Arc<Piece>]| pieces.iter().filter(|piece| self.has(look, piece)).cloned().collect::<Vec<_>>();
        let days = record.days.iter().map(|day| Day { day: day.day, pieces: left(&day.pieces), short: left(&day.short), idle: 0 });
        days.filter(|day| !day.pieces.is_empty() || !day.short.is_empty()).collect()
    }
}

/// How high one line is.
const ROW: f32 = 48.0;
/// How much of what was worked on last shows before there are any words.
const RECENT: usize = 20;
const FIELD: &str = "search field";
const LIST: &str = "search list";

/// A line of what was found.
enum Hit {
    Name(String),
    /// With what stands at its end.
    Project(Arc<Project>, String),
    /// With where else the words were found, and what stands at its end.
    Piece(Arc<Piece>, Option<String>, String),
}

impl Hit {
    fn open(&self, s: &mut State, tx: &mut Tx) {
        match self {
            Hit::Name(_) => {}
            Hit::Project(project, _) => s.show(Page::Project(project.key.clone())),
            Hit::Piece(piece, ..) => s.visit(piece, tx),
        }
    }
}

fn hits(s: &State, look: &Look, record: &Record, words: &Words) -> Vec<Hit> {
    let (today, sieve) = (day_of(s.now), &s.sieves[s.tab]);
    let mut all = Vec::new();
    let mut part = |name: &str, found: Vec<Hit>| {
        if !found.is_empty() {
            all.push(Hit::Name(name.to_string()));
            all.extend(found);
        }
    };
    let of = |project: &Arc<Project>| Hit::Project(project.clone(), lately(record, project, s.past.from(today), sieve));
    let last = |piece: &Piece| if day_of(piece.end) == today { clock(piece.end) } else { day_of(piece.end).brief() };
    match s.tab {
        TIMELINE => {
            for day in sieve.days(look, record).iter() {
                let mut found: Vec<_> = day.pieces.iter().chain(&day.short).filter_map(|piece| Some((piece, words.found(piece)?))).collect();
                found.sort_by_key(|(piece, _)| std::cmp::Reverse(piece.start));
                part(&day.day.near(today), found.into_iter().map(|(piece, by)| Hit::Piece(piece.clone(), by, clock(piece.start))).collect());
            }
        }
        PROJECTS => {
            for (name, projects) in groups(s, look, record) {
                part(name, projects.into_iter().filter(|project| words.name(project)).map(of).collect());
            }
        }
        _ if words.none() => {
            let recent = record.pieces.iter().filter(|piece| sieve.has(look, piece)).take(RECENT);
            part("Recent", recent.map(|piece| Hit::Piece(piece.clone(), None, last(piece))).collect());
        }
        _ => {
            let found = record.find(words);
            let fits = |project: &&Arc<Project>| record.of(project).iter().any(|piece| sieve.has(look, piece));
            part("Projects", found.projects.into_iter().filter(fits).map(of).collect());
            part("Work", found.pieces.into_iter().filter(|(piece, _)| sieve.has(look, piece)).map(|(piece, by)| Hit::Piece(piece.clone(), by, last(piece))).collect());
        }
    }
    all
}

/// The search over a page: a field in place of its heading, and what was found on the panel under it.
pub fn search(s: &State, look: &'static Look, room: Room, typing: f32, record: &Arc<Record>) -> Option<El> {
    let field = s.search.as_ref()?;
    let words = Arc::new(Words::new(&field.text));
    let hits: Arc<[Hit]> = hits(s, look, record, &words).into();
    let first = if words.none() { None } else { hits.iter().position(|hit| !matches!(hit, Hit::Name(_))) };

    let mut list = col().w_full().px(room.side - 8.0).pt(8.0).pb(typing);
    list = if hits.is_empty() {
        let filtered = s.sieves[s.tab].holds();
        let none = match (words.none(), filtered) {
            (true, false) => "Nothing here yet",
            (true, true) => "Nothing fits this filter",
            (false, false) => "Nothing with these words",
            (false, true) => "Nothing with these words fits this filter",
        };
        list.child(quiet(none, look).px(8.0).py(14.0))
    } else {
        let (keys, rows, words) = (hits.clone(), hits.clone(), words.clone());
        list.growth(GrowthSpec::default()).virtual_rows(
            hits.len(),
            ROW,
            move |_: &State, i| {
                Cow::Owned(match &keys[i] {
                    Hit::Name(name) => format!("found under {name}"),
                    Hit::Project(project, _) => format!("found {}", project.key),
                    Hit::Piece(piece, ..) => format!("found {}", piece.line),
                })
            },
            move |_: &State, i| {
                let open = rows.clone();
                let (before, name, by, after) = match &rows[i] {
                    Hit::Name(name) => return label(name, look).role("heading").px(8.0).pt(if i > 0 { 20.0 } else { 10.0 }).pb(6.0),
                    Hit::Project(project, after) => (look.project(project), &project.name, None, after),
                    Hit::Piece(piece, by, after) => (look.piece(piece), &piece.name, by.as_deref(), after),
                };
                let line = line(look, &words, Some(icon(before.icon, 24.0).color(before.ink)), name, by, Some(quiet(after, look).nowrap()));
                line.fill(if first == Some(i) { look.fill } else { Color::TRANSPARENT }).on_press(move |s: &mut State, tx: &mut Tx| open[i].open(s, tx))
            },
        )
    };

    let some = !field.text.is_empty();
    let wide = room.width - 2.0 * room.side - (44.0 + 8.0) - BESIDE;
    let hint = match s.tab {
        TIMELINE => "Search the timeline",
        PROJECTS => "Search projects",
        _ => "Search everything",
    };
    let pill = row()
        .key("search pill")
        .pin(None, Some(room.top + 6.0), Some(room.side + BESIDE), None)
        .animated_width(if s.wide { wide } else { 44.0 }, swift(0.3))
        .h(44.0)
        .pl(14.0)
        .gap(12.0)
        .center_y()
        .corners([22.0, INNER, INNER, 22.0])
        .clip_corners([22.0, INNER, INNER, 22.0])
        .fill(look.card)
        .border(if some { 2.0 } else { 1.0 }, if some { look.primary } else { look.rim })
        .on_mount(|s: &mut State, _: &mut Tx| s.wide = true)
        .child(icon(&icons::SEARCH, 20.0).color(look.soft))
        .child(
            text_input(field, look::BODY_LARGE)
                .key(FIELD)
                .label(hint)
                .placeholder("Search", look.soft)
                .color(look.ink)
                .caret_color(look.primary).selection_color(look.primary.alpha(0.28))
                .grow(1.0)
                .single_line()
                .enter_key_hint(if s.tab == PROJECTS { EnterKeyHint::Search } else { EnterKeyHint::Go })
                .on_edit_opt(|s: &mut State| s.search.as_mut())
                .on_submit(move |s: &mut State, tx: &mut Tx| {
                    if let Some(at) = first {
                        hits[at].open(s, tx);
                    }
                })
                .on_mount(|s: &mut State, tx: &mut Tx| {
                    // Who only chose what to see on Home wants to see it, and not the keyboard.
                    if s.tab != HOME || !s.sieves[HOME].works() {
                        tx.focus_when_shown(FIELD, false);
                    }
                }),
        )
        .children(some.then(|| {
            el().key("search clear")
                .role("button")
                .label("Clear")
                .size(44.0, 44.0)
                .center()
                .radius(22.0)
                .ink(look.ink, 44.0)
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.look_for(true);
                    tx.focus(FIELD, false);
                })
                .child(icon(&icons::CLOSE, 20.0).color(look.soft))
        }));
    Some(
        layer()
            .key("search")
            .fill(look.ground)
            .transition(Transition::opacity())
            .transition_motion(swift(0.2), swift(0.2))
            .child(flat(look, room, 0.0))
            .child(column(room, 0.0, list).key(LIST).keyboard_dismiss_mode(KeyboardDismissMode::OnDrag))
            .children(rim(look, room))
            .child(pill),
    )
}

/// A line with a name in which the words stand out, what else has them, and something at either end.
pub fn line(look: &Look, words: &Words, before: Option<El>, name: &str, by: Option<&str>, after: Option<El>) -> El {
    let said = |said: &str, font, color| rich(said, words.marked(said)).font(font).color(color);
    let middle = col().grow(1.0).shrink().min_w(0.0).child(said(name, look::BODY_LARGE, look.ink).wrap().max_lines(2)).children(by.map(|by| said(by, look::BODY, look.soft).nowrap().truncate()));
    row()
        .role("button")
        .label(about([name, by.unwrap_or_default()]))
        .min_h(ROW)
        .px(8.0)
        .py(8.0)
        .gap(16.0)
        .center_y()
        .radius(16.0)
        .ink(look.ink, ROW)
        .children(before)
        .child(middle)
        .children(after)
}

/// How far the search's right end is from the filter's, and how round the ends are where the two meet.
const BESIDE: f32 = 44.0 + 2.0;
const INNER: f32 = 8.0;

/// The button for the search. It becomes the field for the words.
pub fn seek(s: &State, look: &Look, room: Room) -> El {
    let outer = if s.touch.on("search") { 14.0 } else { 22.0 };
    round(s, look, "search", "Search", &icons::SEARCH, false)
        .corners([outer, INNER, INNER, outer])
        .pin(None, Some(room.top + 6.0), Some(room.side + BESIDE), None)
        .on_press(|s: &mut State, _: &mut Tx| s.look_for(true))
}

/// The button for what a page shows, joined to the search.
pub fn tune(s: &State, look: &Look, room: Room) -> El {
    let outer = if s.menu || s.touch.on("tune") { 14.0 } else { 22.0 };
    let button = round(s, look, "tune", "Filter", &icons::TUNE, s.menu).corners([INNER, outer, outer, INNER]);
    let button = if s.sieves[s.tab].works() && !s.menu { button.fill(look.pale) } else { button };
    button.pin(None, Some(room.top + 6.0), Some(room.side), None).on_press(|s: &mut State, _: &mut Tx| s.menu = !s.menu)
}

/// What the page can be narrowed down to, on a card under its button.
pub fn menu(s: &State, look: &'static Look, room: Room, record: &Record) -> Option<El> {
    if !s.menu {
        return None;
    }
    let sieve = &s.sieves[s.tab];
    let mut groups: Vec<Vec<(String, &'static Icon, Sieve)>> = vec![if s.tab == PROJECTS {
        [("Latest", &icons::SCHEDULE, Order::Latest), ("Most time", &icons::HOURGLASS_EMPTY, Order::Time), ("Name", &icons::SORT_BY_ALPHA, Order::Name)]
            .map(|(words, picture, order)| (words.to_string(), picture, Sieve { order, ..sieve.clone() }))
            .into()
    } else {
        [("Everything", &icons::STACKS, What::All), ("Chats", &icons::FORUM, What::Chats), ("Screen", &icons::DESKTOP_WINDOWS, What::Screen)]
            .map(|(words, picture, what)| (words.to_string(), picture, Sieve { what, ..sieve.clone() }))
            .into()
    }];
    if record.hosts.len() > 1 {
        let all = ("All computers".to_string(), &icons::STACKS, Sieve { host: None, ..sieve.clone() });
        let each = record.hosts.iter().map(|host| (record.computer(&host.id), face(s, look, record, &host.id).0, Sieve { host: Some(host.id.clone()), ..sieve.clone() }));
        groups.push(std::iter::once(all).chain(each).collect());
    }
    let widest = groups.iter().flatten().map(|(words, ..)| measure(words, &[], look::BODY_LARGE, None).0).fold(0.0, f32::max).ceil();
    let width = (widest + 46.0 + 48.0).clamp(151.0, 264.0);
    let mut card = col().w_full();
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            card = card.child(el().h(1.0).mx(17.0).my(5.0).fill(look.hairline));
        }
        for (words, picture, new) in group {
            let on = *sieve == new;
            let color = if on { look.on_pale } else { look.ink };
            let line = row()
                .key(format!("choice {i} {words}"))
                .role("menuitemradio")
                .label(&words)
                .checked(on)
                .h(ROW)
                .mx(5.0)
                .px(12.0)
                .gap(9.0)
                .center_y()
                .radius(ROW / 2.0)
                .fill(if on { look.pale } else { Color::TRANSPARENT })
                .ink(look.ink, ROW)
                .child(icon(picture, 20.0).color(color))
                .child(text(&words).font(look::BODY_LARGE).color(color).nowrap().truncate().w(width - 94.0))
                .child(el().size(20.0, 20.0).children(on.then(|| icon(&icons::CHECK, 20.0).color(color))))
                .on_press(move |s: &mut State, tx: &mut Tx| s.sift(new.clone(), tx));
            card = card.child(line);
        }
    }
    let card = col()
        .key("card")
        .role("menu")
        .hit()
        .pin(None, Some(room.top + 58.0), Some(room.side), None)
        .w(width)
        .py(5.0)
        .card(look, 27.0)
        .afloat(look)
        .origin(1.0, 0.0)
        .transition(Transition::scale(0.9).combined(Transition::opacity()))
        .transition_motion(swift(0.15), swift(0.12))
        .child(card);
    Some(layer().key("menu").role("button").label("Close").on_press(|s: &mut State, _: &mut Tx| s.menu = false).child(card))
}

impl State {
    /// With every letter the list of what was found starts at its top again.
    pub fn restart(&mut self, tx: &mut Tx) {
        let words = self.search.as_ref().map(|field| field.text.as_str()).unwrap_or_default();
        if words != self.sought {
            self.sought = words.to_string();
            tx.scroll_to_instant(LIST, 0.0, 0.0);
        }
    }

    /// Narrows the page down.
    fn sift(&mut self, new: Sieve, tx: &mut Tx) {
        self.menu = false;
        if self.sieves[self.tab] != new {
            // Home has nothing to narrow down but what is searched there.
            if self.tab == HOME && self.search.is_none() {
                self.look_for(true);
            }
            self.sieves[self.tab] = new;
            let list = if self.search.is_some() { LIST } else { crate::state::LISTS[self.tab] };
            tx.scroll_to_instant(list, 0.0, 0.0);
        }
    }
}
