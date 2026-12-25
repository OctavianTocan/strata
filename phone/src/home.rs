//! The first page: what to pick up next, what was done last, and where the week went.

use std::sync::Arc;

use chrono::Duration;
use rune::{Align, El, Shadow, Tx, col, el, icon, row, text};

use crate::feel::{Feel, MOVE_SLOW, Press, about, badge, bar, main, pair, quiet};
use crate::frame::Room;
use crate::icons;
use crate::look::{self, Dated, Look, ago, duration, span};
use crate::meet::{self, HOW};
use crate::projects::item;
use crate::record::{Piece, Record, begin, day_of, spent};
use crate::state::{Page, State};
use crate::store::{Entry, Step};

pub fn home(s: &State, look: &'static Look, room: Room, record: &Arc<Record>) -> El {
    let today = day_of(s.now);
    let from = begin(today - Duration::days(6));
    let next = next(record);
    let recent = recent(record);
    let projects: Vec<_> = record.projects.iter().filter(|project| record.of(project).first().is_some_and(|piece| piece.end > from)).take(6).collect();
    let shares = shares(record, from);
    let mut page = col().w_full();
    if next.is_empty() && recent.is_empty() && projects.is_empty() && shares.is_empty() {
        return page.child(empty(s, look));
    }
    let notices = notices(s, record);
    let mut first = notices.is_empty();
    if !first {
        let mut list = col().key("notices").px(room.side).pt(16.0).gap(12.0);
        for (i, (title, more)) in notices.into_iter().enumerate() {
            list = list.child(notice(look, i, title, more));
        }
        page = page.child(list);
    }
    let mut part = |words: &str, content: El| {
        let top = if std::mem::take(&mut first) { 20.0 } else { 28.0 };
        let name = text(words.to_string()).font(look::BODY).color(look.soft).role("heading").pt(top).pb(10.0).px(4.0);
        // The notices above come and go: without a name of its own, a part would be taken for its neighbour then.
        col().key(words.to_string()).px(room.side).child(name).child(content)
    };
    if !next.is_empty() {
        let mut list = col();
        for (i, step) in next.into_iter().enumerate() {
            list = list.child(todo(look, record, i, step));
        }
        page = page.child(part("Pick up next", list));
    }
    if !recent.is_empty() {
        let count = recent.len();
        let mut list = col().gap(2.0);
        for (i, piece) in recent.into_iter().enumerate() {
            let day = day_of(piece.start);
            let kind = look.piece(piece);
            let more = about([
                &format!("{}{}", day.before(today), span(piece.start, piece.end)),
                piece.project.as_ref().map_or("", |project| &project.name),
            ]);
            let aim = piece.clone();
            let title = text(piece.name.clone()).font(look::TITLE).color(look.ink).wrap();
            // While the piece is on its way to the timeline, its place here stays empty.
            let trip = s.trip.as_ref().filter(|trip| trip.line == piece.line).map(|trip| trip.since.is_some());
            let key = format!("recent {}{}", piece.id, if trip == Some(true) { " gone" } else { "" });
            let row = bar(s, look, key, (i, count))
                .child(badge(kind.tint, icon(kind.icon, 20.0).color(kind.tint.on)))
                .child(pair(title, Some(quiet(more, look).wrap())))
                .on_press(move |s: &mut State, tx: &mut Tx| s.visit(&aim, tx));
            list = list.child(match trip {
                None => row,
                Some(false) => row.matched("trip"),
                Some(true) => row.opacity(0.0).inert(),
            });
        }
        page = page.child(part("Recent", list));
    }
    if !projects.is_empty() {
        let mut list = col();
        for project in projects {
            list = list.child(item(s, look, record, project, from, "home"));
        }
        page = page.child(part("Projects this week", list));
    }
    if !shares.is_empty() {
        page = page.child(part("Where the week went", spread(look, shares)));
    }
    page
}

/// What every computer would do next, taken in turns.
fn next(record: &Record) -> Vec<&Step> {
    let most = record.hosts.iter().map(|host| host.next.len()).max().unwrap_or(0);
    (0..most).flat_map(|i| record.hosts.iter().filter_map(move |host| host.next.get(i))).take(3).collect()
}

/// The newest pieces of work, each of them once.
fn recent(record: &Record) -> Vec<&Arc<Piece>> {
    let mut seen: Vec<&Arc<Piece>> = Vec::new();
    for piece in record.days.iter().flat_map(|day| &day.pieces) {
        if seen.len() < 5 && seen.iter().all(|other| other.id != piece.id) {
            seen.push(piece);
        }
    }
    seen
}

/// How long everything of a kind took, the longest first.
fn shares(record: &Record, from: i64) -> Vec<(String, i64)> {
    let mut kinds: Vec<(String, Vec<Arc<Entry>>)> = Vec::new();
    for entry in record.steps.iter().filter(|entry| entry.start >= from) {
        match kinds.iter_mut().find(|(kind, _)| *kind == entry.category) {
            Some((_, entries)) => entries.push(entry.clone()),
            None => kinds.push((entry.category.clone(), vec![entry.clone()])),
        }
    }
    let mut shares: Vec<_> = kinds.into_iter().map(|(kind, entries)| (kind, spent(&entries))).filter(|(_, time)| *time > 0).collect();
    shares.sort_by_key(|(_, time)| -time);
    shares
}

fn notices(s: &State, record: &Record) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut troubles: Vec<(String, Vec<String>)> = Vec::new();
    for host in &record.hosts {
        let name = record.computer(&host.id).to_string();
        if s.lines.refused.contains(&host.id) {
            all.push((format!("{name} no longer knows this {}", HOW.place), String::from("Add it again to see its new entries.")));
        } else if s.waited && !s.lines.connected.contains(&host.id) && host.seen + 3600 < s.now {
            all.push((format!("{name} is out of reach"), match host.seen {
                0 => String::from("New entries arrive when it is awake."),
                seen => format!("Last connected {}. New entries arrive when it is awake.", ago(seen, s.now)),
            }));
        } else {
            for text in &host.trouble {
                // The same trouble on several computers, like a used-up ChatGPT limit, is one notice.
                match troubles.iter_mut().find(|(known, _)| known == text) {
                    Some((_, names)) => names.push(name.clone()),
                    None => troubles.push((text.clone(), vec![name.clone()])),
                }
            }
        }
    }
    all.extend(troubles.into_iter().map(|(text, names)| match &names[..] {
        [name] => (format!("{name} needs a look"), text),
        _ => (text, names.join(", ")),
    }));
    all
}

fn notice(look: &Look, i: usize, title: String, more: String) -> El {
    col()
        .key(format!("notice {i}"))
        .touched(format!("notice {i}"))
        .role("button")
        .card(look, 28.0)
        .padding(20.0)
        .gap(2.0)
        .press(look.ink.alpha(0.05))
        .child(text(title).font(look::TITLE).color(look.ink).wrap())
        .child(quiet(more, look).wrap())
        .on_press(|s: &mut State, _: &mut Tx| s.show(Page::Computers))
}

fn todo(look: &'static Look, record: &Record, i: usize, step: &Step) -> El {
    let project = record.project(&step.project);
    let (picture, color) = project.map_or((&icons::FLAG, look.soft), |project| {
        let kind = look.project(project);
        (kind.icon, kind.ink)
    });
    let mut words = col().grow(1.0).w(0.0).gap(4.0).child(pair(
        text(step.title.clone()).font(look::TITLE).color(look.ink).wrap(),
        (!step.why.is_empty()).then(|| quiet(step.why.clone(), look).wrap()),
    ));
    if let Some(project) = project {
        words = words.child(text(project.name.clone()).font(look::LABEL_STRONG).color(look.soft).truncate());
    }
    let line = row()
        .key(format!("next {i}"))
        .touched(format!("next {i}"))
        .mx(-8.0)
        .px(8.0)
        .py(10.0)
        .gap(16.0)
        .items_start()
        .radius(16.0)
        .child(icon(picture, 24.0).color(color))
        .child(words);
    match project.map(|project| project.key.clone()) {
        Some(key) => line.role("button").press(look.ink.alpha(0.07)).on_press(move |s: &mut State, _: &mut Tx| s.show(Page::Project(key.clone()))),
        None => line,
    }
}

fn spread(look: &Look, shares: Vec<(String, i64)>) -> El {
    let most = shares[0].1 as f32;
    let mut card = col().card(look, 28.0).pl(20.0).pt(18.0).pr(20.0).pb(22.0).gap(18.0);
    for (kind, time) in shares {
        let paint = look.kind(&kind);
        let part = (time as f32 / most).max(0.04);
        let mut bar = row().h(12.0).gap(4.0).child(el().h_full().grow(part).radius(6.0).fill(paint.ink));
        if part < 0.97 {
            bar = bar.child(el().h_full().grow(1.0 - part).radius(6.0).fill(paint.tint.back));
        }
        let words = row().items_center().gap(12.0).child(text(kind.to_string()).font(look::BODY).color(look.ink).grow(1.0)).child(quiet(duration(time), look));
        card = card.child(col().gap(8.0).child(words).child(bar));
    }
    card
}

/// Before the first computer is there: what the app is for, and the way in.
pub fn invite(s: &State, look: &'static Look, room: Room) -> El {
    let side = ((room.width - 480.0) / 2.0).max(24.0);
    col()
        .w(room.width)
        .h(room.height)
        .gradient(look.ground, look.pale)
        .pl(side)
        .pr(side)
        .pt(room.top + room.height * 0.08)
        .pb(room.below + 40.0)
        .items_center()
        .child(emblem(s, look))
        .child(
            col()
                .grow(1.0)
                .justify_center()
                .items_center()
                .gap(14.0)
                .child(text("See what you did today").font(look::DISPLAY).color(look.ink).role("heading").wrap().align(Align::Center))
                .child(
                    text(HOW.first).font(look::BODY_LARGE).color(look.soft).wrap().align(Align::Center).max_w(340.0),
                ),
        )
        .child(main(s, look, "scan", HOW.button, HOW.picture, true).w_full().on_press(meet::add))
        .children(HOW.either.then(|| meet::other(s, look).w_full()))
}

fn emblem(s: &State, look: &Look) -> El {
    let f = if s.fanned { 1.0 } else { 0.0 };
    let square = |x: f32, y: f32, turn: f32| el().absolute(x, y).size(173.0, 173.0).radius(54.0).rotate(turn.to_radians()).rotate_motion(MOVE_SLOW).motion(MOVE_SLOW);
    el().size(270.0, 270.0)
        .child(square(49.0 + 38.0 * f, 51.0 - 7.0 * f, 16.0 * f).fill(look.sage.back))
        .child(square(49.0 - 38.0 * f, 51.0 - 8.0 * f, -16.0 * f).fill(look.second))
        .child(
            square(49.0, 51.0, 0.0)
                .fill(look.primary)
                .shadow(12.0, 26.0, look.lift)
                .child(icon(&icons::LOGO, 248.0).color(look.on_primary).absolute(-37.5, -37.5)),
        )
}

/// A computer is there, but nothing has arrived from it yet.
fn empty(s: &State, look: &Look) -> El {
    let f = if s.fanned { 1.0 } else { 0.0 };
    let card = |x: f32, y: f32, (w, h): (f32, f32), turn: f32, fill, first, lines: [f32; 3]| {
        let line = |i: usize| el().h(if i == 0 { 10.0 } else { 8.0 }).w_frac(lines[i]).radius(5.0).fill(if i == 0 { first } else { look.line });
        col()
            .absolute(x, y)
            .size(w, h)
            .radius(25.0)
            .padding(20.0)
            .gap(12.0)
            .fill(fill)
            .box_shadow(Shadow { x: 0.0, y: 10.0, blur: 25.0, spread: 0.0, color: look.lift, inset: false })
            .rotate(turn.to_radians())
            .rotate_motion(MOVE_SLOW)
            .motion(MOVE_SLOW)
            .child(line(0))
            .child(line(1))
            .child(line(2))
    };
    let cards = el()
        .size(300.0, 188.0)
        .child(card(85.0 - 79.0 * f, 32.0 + 23.0 * f, (130.0, 115.0), -10.0 * f, look.peach.back, look.primary.alpha(0.6), [0.5, 0.81, 0.62]))
        .child(card(85.0 + 81.0 * f, 32.0, (130.0, 115.0), 10.0 * f, look.sage.back, look.tertiary, [0.5, 0.81, 0.62]))
        .child(card(75.0, 25.0, (150.0, 130.0), 0.0, look.card, look.primary, [0.6, 0.99, 0.78]));
    col()
        .w_full()
        .px(32.0)
        .pt(142.0)
        .pb(120.0)
        .gap(10.0)
        .items_center()
        .child(cards)
        .child(text("Your day will show up here").font(look::HEADLINE).color(look.ink).role("heading").wrap().align(Align::Center).pt(14.0))
        .child(text("The first entry arrives after a few minutes at the computer.").font(look::BODY_LARGE).color(look.soft).wrap().align(Align::Center))
}
