//! Everything that happened, day after day, like the schedule of a calendar.

use std::borrow::Cow;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use rune::{El, GrowthSpec, Shape, Span, Transition, Tx, col, el, icon, rich, row, text};

use crate::computers::face;
use crate::feel::{FADE, FADE_FAST, Feel, MOVE, Press, about, folds, mark, quiet};
use crate::frame::Room;
use crate::icons;
use crate::look::{self, Dated, Look, duration, span};
use crate::record::{Day, Move, Piece, Record, day_of, spent};
use crate::shapes::shape;
use crate::state::{Page, State};
use crate::store::Entry;

/// The width of the column with the dates.
const DATES: f32 = 56.0;
/// The room below the last row of a day.
const ROOM: f32 = 16.0;
/// Where the text of a piece of work starts, when it is closed and when it is open.
const CLOSED: f32 = 34.0;
const OPEN: f32 = 69.0;
/// How far from the corner of an open piece of work the middle of its icon is, which is also the middle of its first line.
const MIDDLE: f32 = 35.0;
/// The room above and below an open card, and under its last line.
const GAP: f32 = 6.0;
const FOOT: f32 = 13.0;
/// How far below the top of a step the line from the icon bends towards it.
const BEND: f32 = 22.0;
/// The line stands this far left of the text.
pub const LINE: f32 = OPEN - MIDDLE;

/// A row of the timeline: the name of a month, or a day, with where it is in the record. Today may have nothing yet.
#[derive(Clone, Copy)]
enum Row {
    Month(NaiveDate),
    Day(NaiveDate, Option<usize>),
}

impl Row {
    fn day(self) -> NaiveDate {
        let (Self::Month(day) | Self::Day(day, _)) = self;
        day
    }
}

/// The days, newest first, with the name of each month before its days. The month we are in goes without.
fn schedule(days: &[Day], today: NaiveDate) -> Vec<Row> {
    let mut rows = Vec::with_capacity(days.len() + 8);
    if days.first().is_none_or(|first| first.day < today) {
        rows.push(Row::Day(today, None));
    }
    let mut month = (today.year(), today.month());
    for (i, Day { day, .. }) in days.iter().enumerate() {
        if (day.year(), day.month()) != month {
            month = (day.year(), day.month());
            rows.push(Row::Month(*day));
        }
        rows.push(Row::Day(*day, Some(i)));
    }
    rows
}

pub fn timeline(s: &State, look: &'static Look, room: Room, record: &Arc<Record>) -> El {
    let days = s.sieves[crate::state::TIMELINE].days(look, record);
    let rows: Arc<[Row]> = schedule(&days, day_of(s.now)).into();
    let (record, seen, named) = (record.clone(), rows.clone(), rows.clone());
    col()
        .key("days")
        .w_full()
        .pl(room.side - 8.0)
        .pr(room.side)
        .pt(14.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            rows.len(),
            320.0,
            move |_: &State, i| {
                Cow::Owned(match named[i] {
                    Row::Month(day) => format!("month {day}"),
                    Row::Day(day, _) => format!("day {day}"),
                })
            },
            move |s: &State, i| match rows[i] {
                Row::Month(first) => month(look, first),
                Row::Day(date, at) => day(s, look, &record, date, at.map(|at| &days[at])),
            },
        )
        .on_visible_rows(move |s: &mut State, shown| {
            let first = seen.get(shown.start).map(|row| row.day());
            let month = |day: Option<NaiveDate>| day.map(|day| (day.year(), day.month()));
            month(std::mem::replace(&mut s.month, first)) != month(first)
        })
}

fn month(look: &Look, first: NaiveDate) -> El {
    row()
        .role("heading")
        .items_baseline()
        .gap(8.0)
        .pl(12.0)
        .pt(14.0)
        .pb(10.0)
        .child(text(first.month_name(first)).font(look::HEADLINE_LARGE).color(look.ink))
        .child(text(first.year().to_string()).font(look::BODY_LARGE).color(look.soft))
}

fn day(s: &State, look: &'static Look, record: &Arc<Record>, date: NaiveDate, day: Option<&Day>) -> El {
    let mut works = col().key("works").grow(1.0).flex_basis(0.0).min_w(0.0).gap(2.0).min_h(62.0 + ROOM).pb(ROOM).growth(folds());
    match day {
        None => {
            works = works.child(text("Nothing yet today.").key("nothing").font(look::BODY_LARGE).color(look.soft).pt(18.0));
            // An empty day says what it waits for.
            if let Some(trouble) = record.hosts.iter().flat_map(|host| &host.trouble).next() {
                works = works.child(quiet(trouble.clone(), look).key("waits").wrap().pt(2.0));
            }
        }
        Some(day) => {
            // It may have begun on an earlier day, but it goes on today.
            let now = s.current().filter(|_| date == day_of(s.now)).map(|piece| piece.id.as_str());
            let (going, done): (Vec<_>, Vec<_>) = day.pieces.iter().partition(|piece| Some(piece.id.as_str()) == now);
            for piece in going {
                works = works.child(work(s, look, record, piece, true));
            }
            for piece in done {
                works = works.child(work(s, look, record, piece, false));
            }
            if !day.short.is_empty() {
                works = works.child(short(s, look, record, day));
            }
            if day.idle > 0 {
                works = works.child(idle(look, day.idle));
            }
        }
    }
    row().w_full().items_start().child(dated(look, date, date == day_of(s.now))).child(works)
}

/// Stays at the top while the rows of its day pass, and leaves with the last of them.
fn dated(look: &Look, day: NaiveDate, today: bool) -> El {
    let (back, on) = if today { (look.primary, look.on_primary) } else { (look.primary.alpha(0.0), look.ink) };
    col()
        .role("heading")
        .label(day.title())
        .sticky_top(4.0)
        .w(DATES)
        .pt(4.0)
        .pb(ROOM)
        .gap(2.0)
        .items_center()
        .child(
            text(day.weekday().chars().take(3).collect::<String>())
                .font(look::LABEL_STRONG)
                .color(if today { look.primary } else { look.soft }),
        )
        .child(el().size(40.0, 40.0).center().radius(20.0).fill(back).child(text(day.day().to_string()).font(look::TITLE_LARGE).color(on)))
}

/// A piece of work. It opens in place: its icon grows into the shape of its project, a card appears around it, and lines lead from the icon to
/// the steps.
pub fn work(s: &State, look: &'static Look, record: &Arc<Record>, piece: &Arc<Piece>, now: bool) -> El {
    let id = if now { format!("-{}", piece.line) } else { piece.line.clone() };
    let open = s.open.contains(&id) != now;
    let kind = look.piece(piece);
    let drawn = shape(piece.project.as_ref().map(|project| project.number));
    // Both texts travel together from the place of the closed one to the place of the open one.
    let way = (OPEN - CLOSED, GAP + MIDDLE - 14.0 - 6.0);
    let words = if open {
        whole(s, look, record, piece, now).key("whole").transition(faded(-way.0, -way.1))
    } else {
        brief(look, piece, span(piece.start, piece.end)).key("brief").transition(faded(way.0, way.1))
    };
    let card = el()
        .touched(format!("work {}", piece.line))
        .role("button")
        .label(piece.name.clone())
        .expanded(open)
        .mx(if open { 0.0 } else { -8.0 })
        .my(if open { GAP } else { 0.0 })
        .pl(if open { OPEN } else { CLOSED + 8.0 })
        .pr(if open { 16.0 } else { 8.0 })
        .pt(if open { MIDDLE - 14.0 } else { 6.0 })
        .pb(if open { FOOT } else { 6.0 })
        .radius(if open { 28.0 } else { 16.0 })
        .growth_card(if open { GAP } else { 0.0 }, 0.0)
        .press(look.ink.alpha(if open { 0.03 } else { 0.07 }))
        .on_press(move |s: &mut State, _: &mut Tx| s.turn(&id))
        .child(words.transition_motion(MOVE, MOVE).transition_opacity_motion(FADE, FADE_FAST));
    // The card is there only while the piece is open; its lower edge moves with the row's.
    let back = open.then(|| {
        el().key("back")
            .pin(Some(0.0), Some(GAP), Some(0.0), Some(GAP))
            .radius(28.0)
            .fill(look.card)
            .border(1.0, look.rim)
            .shadow(6.0, 14.0, look.lift)
            .growth_card(GAP, 0.0)
            .inert()
            .transition(Transition::opacity())
            .transition_motion(FADE_FAST, FADE)
            .exit_delay(0.08)
    });
    let shift = if open { MIDDLE - 12.0 } else { 0.0 };
    let mark = mark(&kind, drawn, open, now).key("mark").absolute(12.0 - 21.0, 18.0 - 21.0).offset(shift, shift).offset_motion(MOVE).inert();
    let mut inside = col().key("in").w_full().transition(Transition::none()).children(back).child(card).child(mark);
    if s.came.0 == piece.line {
        // It comes flying from Home, each time as a new one.
        inside = inside.key(format!("in {}", s.came.1));
        if s.under_way() {
            inside = inside.matched("trip").matched_motion(MOVE);
        }
    }
    col().key(piece.line.clone()).w_full().fold_glide(MOVE).fold_feather(GAP + FOOT).child(inside)
}

/// Fades in on its way from there, and fades out on its way to there.
fn faded(x: f32, y: f32) -> Transition {
    Transition::opacity().combined(Transition::offset(x, y))
}

/// A piece of work in two lines.
pub fn brief(look: &Look, piece: &Piece, at: String) -> El {
    let began = day_of(piece.whole().start);
    // That it goes on for days says more than how many steps today had.
    let more = if began < day_of(piece.start) {
        format!("since {}", began.brief())
    } else if piece.moves.len() > 1 {
        format!("{} steps", piece.moves.len())
    } else {
        String::new()
    };
    col()
        .w_full()
        .child(
            row()
                .items_start()
                .gap(10.0)
                .child(text(piece.name.clone()).font(look::TITLE).color(look.ink).wrap().grow(1.0).flex_basis(0.0))
                .child(logos(look, &piece.steps, 3).mt(4.0)),
        )
        .child(quiet(about([&at, &more.replace(' ', "\u{A0}")]), look).wrap())
}

/// The AIs that took part.
pub fn logos(look: &Look, steps: &[Arc<Entry>], most: usize) -> El {
    let mut shown: Vec<look::Ai> = Vec::new();
    for ai in steps.iter().flat_map(|step| look.ais(step)) {
        if shown.len() < most && shown.iter().all(|other| other.name != ai.name) {
            shown.push(ai);
        }
    }
    let mut row = row().gap(4.0);
    for ai in shown {
        row = row.child(icon(ai.logo, 16.0).color(ai.color).label(ai.name));
    }
    row
}

/// Whether the steps of a piece of work differ in who took part. If they don't, it is enough to say it once beside its name.
pub fn differs(look: &Look, piece: &Piece) -> bool {
    let who = |step: &Move| {
        let mut names: Vec<_> = step.entries.iter().flat_map(|entry| look.ais(entry)).map(|ai| ai.name).collect();
        names.sort_unstable();
        names.dedup();
        names
    };
    piece.moves.windows(2).any(|two| who(&two[0]) != who(&two[1]))
}

/// An open piece of work: what it is, where it stands, and its steps, newest first.
fn whole(s: &State, look: &'static Look, record: &Arc<Record>, piece: &Arc<Piece>, now: bool) -> El {
    let differs = differs(look, piece);
    let single = piece.single();
    // Long words need all the room on a narrow page. The logos are told in words further down.
    let narrow = s.width.get() < 320.0;
    let size = if narrow { look::SHEET } else { look::TITLE_LARGE };
    let mut title = row()
        .items_start()
        .gap(10.0)
        .child(text(piece.name.clone()).role("heading").font(size).color(look.ink).wrap_anywhere().grow(1.0).flex_basis(0.0).min_w(0.0));
    if !differs && !narrow {
        title = title.child(logos(look, &piece.steps, 3).mt(6.0));
    }
    let mut head = col().w_full().child(title).child(if now {
        let words = format!("Now · since {}", at(piece.start));
        rich(words, vec![Span::new(0, 3).color(look.primary).bold()]).font(look::BODY).color(look.soft)
    } else {
        let name = piece.project.as_ref().map_or("", |project| &project.name);
        let today = if day_of(piece.start) == day_of(s.now) { " today" } else { "" };
        let time = if single { span(piece.start, piece.end) } else { format!("{}{today}", duration(piece.time)) };
        quiet(about([name, &time]), look).wrap()
    });
    if !piece.now.is_empty() {
        head = head.child(text(piece.now.clone()).font(look::BODY).color(look.said()).wrap().pt(8.0));
    }
    if single {
        head = head.children(crate::tasks::ticks(look, record, &piece.steps[0]).map(|ticks| ticks.pt(10.0)));
        head = head.child(origin(s, look, record, &piece.steps[0], false).pt(8.0));
    } else {
        head = head.pb(4.0).child(stem(look, MIDDLE - 8.0 + 14.0));
    }
    let mut all = col().w_full().growth(folds()).child(head.key("head"));
    if !single {
        let every = format!("{}+", piece.line);
        let most = if piece.moves.len() < 6 || s.open.contains(&every) { piece.moves.len() } else { 4 };
        let hidden = piece.moves.len() - most;
        for (i, one) in piece.moves.iter().take(most).enumerate() {
            all = all.child(arrives(i, step(s, look, record, one, at(one.start), differs).child(branch(look, hidden == 0 && i + 1 == most))));
        }
        if hidden > 0 {
            let words = if hidden == 1 { "1 earlier step".into() } else { format!("{hidden} earlier steps") };
            let key = format!("earlier {}", piece.line);
            all = all.child(arrives(
                most,
                row()
                    .touched(key)
                    .role("button")
                    .mx(-8.0)
                    .px(8.0)
                    .min_h(44.0)
                    .radius(14.0)
                    .items_center()
                    .gap(4.0)
                    .press(look.ink.alpha(0.07))
                    .on_press(move |s: &mut State, _: &mut Tx| s.turn(&every))
                    .child(quiet(words, look))
                    .child(icon(&icons::KEYBOARD_ARROW_DOWN, 18.0).color(look.soft))
                    .child(branch(look, true)),
            ));
        }
    }
    if piece.whole().steps.len() > piece.steps.len() {
        let words = about([&format!("Since {}", day_of(piece.whole().start).brief()), &duration(piece.whole().time)]);
        let id = piece.id.clone();
        all = all.child(more(look, format!("all {}", piece.line), words, move |s| s.show(Page::Piece(id.clone()))));
    } else if let Some(project) = &piece.project {
        let key = project.key.clone();
        all = all.child(more(look, format!("all {}", piece.line), format!("All of {}", project.name), move |s| s.show(Page::Project(key.clone()))));
    }
    all
}

/// The time of day.
pub fn at(time: i64) -> String {
    span(time, time)
}

/// Comes in one after the other when a piece of work opens.
fn arrives(i: usize, child: El) -> El {
    child.transition(Transition::opacity().combined(Transition::offset(0.0, -8.0))).enter_delay(0.03 * i as f32)
}

/// The line that leads down from the icon to the steps.
pub fn stem(look: &Look, from: f32) -> El {
    el().pin(Some(-LINE - 0.75), Some(from), None, Some(0.0)).w(1.5).fill(look.line)
}

/// The part of the line beside a step: it bends towards the step, and goes on when another one follows.
pub fn branch(look: &Look, last: bool) -> El {
    const ROUND: f32 = 9.0;
    let mut points = vec![[1.0, 0.0]];
    points.extend((0..=8).map(|i| {
        let turn = FRAC_PI_2 * i as f32 / 8.0;
        [1.0 + ROUND * (1.0 - turn.cos()), BEND - ROUND + ROUND * turn.sin()]
    }));
    points.push([LINE - 6.0 + 1.0, BEND]);
    // A step is 8 wider than its text on both sides, and so is where its corner is.
    let bend = el().size(LINE, BEND + 2.0).shape(Shape::new().stroke(points, 1.5, look.line));
    let line = el().pin(Some(8.0 - LINE - 1.0), Some(0.0), None, Some(0.0)).w(LINE).child(bend);
    if last { line } else { line.child(el().pin(Some(0.25), Some(BEND - ROUND), None, Some(0.0)).w(1.5).fill(look.line)) }
}

/// Leads to a page with all of something.
pub fn more(look: &Look, key: String, words: String, act: impl Fn(&mut State) + 'static) -> El {
    row()
        .touched(key)
        .role("button")
        .mx(-8.0)
        .mt(4.0)
        .px(8.0)
        .min_h(44.0)
        .radius(14.0)
        .items_center()
        .press(look.ink.alpha(0.07))
        .on_press(move |s: &mut State, _: &mut Tx| act(s))
        .child(text(words).font(look::LABEL_LARGE).color(look.ink).wrap().grow(1.0).flex_basis(0.0))
        .child(icon(&icons::CHEVRON_RIGHT, 20.0).color(look.soft))
}

/// A step of a piece of work, a row in a list of `folds`. Its summary unfolds below its name.
pub fn step(s: &State, look: &'static Look, record: &Arc<Record>, step: &Move, at: String, who: bool) -> El {
    let open = s.open.contains(&step.key);
    let key = step.key.clone();
    let mut name = row()
        .w_full()
        .items_start()
        .gap(6.0)
        .child(text(step.name.clone()).font(look::STEP).color(look.ink).wrap().grow(1.0).flex_basis(0.0));
    if who {
        name = name.child(logos(look, &step.entries, 2).mt(2.0));
    }
    let mut all = col()
        .touched(format!("step {}", step.key))
        .fold_glide(MOVE)
        .role("button")
        .expanded(open)
        .mx(-8.0)
        .px(8.0)
        .py(BEND - 10.0)
        .radius(14.0)
        .press(look.ink.alpha(0.07))
        .on_press(move |s: &mut State, _: &mut Tx| s.turn(&key))
        .child(name.child(text(at).font(look::LABEL).color(look.soft).mt(2.0)));
    if open {
        let several = step.entries.len() > 1;
        let mut told = col().key("told").w_full().pt(4.0).gap(12.0).transition(Transition::opacity()).transition_motion(FADE, FADE_FAST);
        for entry in &step.entries {
            let words = if entry.summary.is_empty() { &entry.title } else { &entry.summary };
            let words = text(words.clone()).font(look::BODY).color(look.said()).wrap();
            told = told.child(col().w_full().gap(4.0).child(words).children(crate::tasks::ticks(look, record, entry)).child(origin(s, look, record, entry, several)));
        }
        all = all.child(told);
    }
    all
}

/// Where an entry comes from, and the way to the chat it was made from.
pub fn origin(s: &State, look: &'static Look, record: &Arc<Record>, entry: &Arc<Entry>, several: bool) -> El {
    let place = place(look, record, entry);
    let place = if several { about([&span(entry.start, entry.end), &place]) } else { place };
    let computer = (!record.computer(&entry.host).is_empty()).then(|| {
        let (picture, tint) = face(s, look, record, &entry.host);
        icon(picture, 16.0).color(tint.on)
    });
    let chat = crate::chat::of(entry).map(|_| {
        let entry = entry.clone();
        row()
            .key(format!("chat {}", entry.id))
            .role("button")
            .label("Open chat")
            .h(36.0)
            .px(14.0)
            .center_y()
            .radius(18.0)
            .fill(look.fill)
            .ink(look.ink, 36.0)
            .child(text("Open chat").font(look::LABEL_LARGE).color(look.ink).nowrap())
            .on_press(move |s: &mut State, _: &mut Tx| s.read(&entry))
    });
    let words = text(place).font(look::LABEL).color(look.soft).wrap().shrink().min_w(0.0);
    let whose = row().min_h(20.0).max_w_full().shrink().min_w(0.0).center_y().gap(6.0).children(computer).child(words);
    // The button takes a line of its own where there's little room.
    row().w_full().flex_wrap().center_y().gaps(8.0, 14.0).child(whose).children(chat)
}

/// Who did it on which computer, and how long it took: "Codex on Linux, 18 min".
pub fn place(look: &Look, record: &Record, entry: &Entry) -> String {
    let who = look.ais(entry).into_iter().map(|ai| ai.name).collect::<Vec<_>>().join(" and ");
    let on = record.computer(&entry.host);
    let time = duration(entry.end - entry.start);
    match (who.is_empty(), on.is_empty()) {
        (false, false) => format!("{who} on {on}, {time}"),
        (true, true) => time,
        _ => format!("{who}{on}, {time}"),
    }
}

/// Everything of a day that took only a few minutes.
fn short(s: &State, look: &'static Look, record: &Arc<Record>, day: &Day) -> El {
    let id = format!("short {}", day.day);
    let open = s.open.contains(&id);
    let time = spent(&day.short.iter().flat_map(|piece| piece.steps.iter().cloned()).collect::<Vec<_>>());
    let head = row()
        .touched(id.clone())
        .role("button")
        .expanded(open)
        .self_start()
        .ml(CLOSED - 8.0)
        .px(8.0)
        .min_h(44.0)
        .radius(16.0)
        .items_center()
        .gap(4.0)
        .press(look.ink.alpha(0.07))
        .on_press(move |s: &mut State, _: &mut Tx| s.turn(&id))
        .child(quiet(about([&format!("{} short things", day.short.len()), &duration(time)]), look))
        .child(
            icon(&icons::KEYBOARD_ARROW_DOWN, 18.0).color(look.soft).rotate(if open { std::f32::consts::PI } else { 0.0 }).rotate_motion(MOVE),
        );
    let mut all = col().key("short").w_full().fold_glide(MOVE).child(head);
    if open {
        let mut pieces = col().key("pieces").w_full().gap(2.0).growth(folds());
        for piece in &day.short {
            pieces = pieces.child(work(s, look, record, piece, false));
        }
        all = all.child(pieces);
    }
    all
}

fn idle(look: &Look, seconds: i64) -> El {
    row()
        .key("idle")
        .min_h(40.0)
        .items_center()
        .gap(CLOSED - 24.0)
        .child(el().w(24.0).center().child(icon(&icons::BEDTIME, 18.0).color(look.muted)))
        .child(text(format!("Idle · {}", duration(seconds))).font(look::BODY).color(look.muted))
}
