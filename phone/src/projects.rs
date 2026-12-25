//! The projects: the list of them, a page for each, and the whole story of a piece of work.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use chrono::{Datelike, Duration, NaiveDate};
use rune::{El, Haptic, Icon, Transition, Tx, col, el, icon, row, text};

use crate::base::base;
use crate::feel::{Act, FADE, FADE_FAST, Feel, MOVE, MOVE_FAST, Press, about, folds, loader, mark, pane, quiet, round, twins};
use crate::frame::Room;
use crate::icons;
use crate::look::{self, Dated, Kind, Look, duration, span};
use crate::record::{Move, Piece, Project, Record, begin, day_of, part, spent};
use crate::shapes::shape;
use crate::search::{Order, Sieve};
use crate::state::{HOME, PROJECTS, Page, Sheet, State};
use crate::store::{Entry, Label, Place, Task, Wanted};
use crate::tasks::tick;
use crate::timeline::{LINE, at, branch, brief, differs, logos, more, origin, stem, step};

/// Where the words beside the line begin. The mark stands so that the line comes out of its middle.
const START: f32 = 58.0;
const MARK: f32 = START - LINE - 21.0;

/// How far back the list looks.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Past {
    #[default]
    Week,
    Month,
    Always,
}

impl Past {
    const ALL: [Self; 3] = [Self::Week, Self::Month, Self::Always];

    fn name(self) -> &'static str {
        ["Week", "Month", "All time"][self as usize]
    }

    fn title(self) -> &'static str {
        ["This week", "Last 30 days", "All"][self as usize]
    }

    pub fn from(self, today: NaiveDate) -> i64 {
        begin(today - Duration::days([6, 29, 36499][self as usize]))
    }
}

/// How long was spent on something since then.
pub fn since(pieces: &[Arc<Piece>], from: i64, host: Option<&String>) -> i64 {
    let steps: Vec<_> = pieces.iter().flat_map(|piece| &piece.steps).filter(|step| step.start >= from && host.is_none_or(|host| step.host == *host)).cloned().collect();
    spent(&steps)
}

/// How much time went into a project since then, or the day on which the last of it happened.
pub fn lately(record: &Record, project: &Project, from: i64, sieve: &Sieve) -> String {
    let pieces = record.of(project);
    let time = since(pieces, from, sieve.host.as_ref());
    if time > 0 { duration(time) } else { day_of(pieces[0].end).brief() }
}

/// The projects that the page shows, in their groups.
pub fn groups<'a>(s: &State, look: &Look, record: &'a Record) -> [(&'static str, Vec<&'a Arc<Project>>); 4] {
    let (from, sieve) = (s.past.from(day_of(s.now)), &s.sieves[PROJECTS]);
    let mut all: Vec<_> = record.projects.iter().filter(|project| record.of(project).iter().any(|piece| sieve.has(look, piece))).collect();
    match sieve.order {
        Order::Latest => {}
        Order::Time => all.sort_by_cached_key(|project| std::cmp::Reverse(since(record.of(project), from, sieve.host.as_ref()))),
        Order::Name => all.sort_by_cached_key(|project| project.name.to_lowercase()),
    }
    let mut groups = [("Pinned", Vec::new()), (s.past.title(), Vec::new()), ("Earlier", Vec::new()), ("Hidden", Vec::new())];
    for project in all {
        let group = if project.hidden {
            3
        } else if project.pinned {
            0
        } else if record.of(project)[0].end > from {
            1
        } else {
            2
        };
        groups[group].1.push(project);
    }
    groups
}

pub fn projects(s: &State, look: &'static Look, room: Room, record: &Arc<Record>) -> El {
    let from = s.past.from(day_of(s.now));
    let groups = groups(s, look, record);
    let mut list = col().w_full().px(room.side).pt(12.0).growth(folds());
    if groups.iter().all(|(_, projects)| projects.is_empty()) {
        let words = if s.sieves[PROJECTS].holds() { "No projects fit this filter." } else {
            "Projects show up here by themselves once your computers know what you work on."
        };
        list = list.child(text(words).key("none").font(look::BODY_LARGE).color(look.soft).wrap().pt(12.0));
    } else {
        list = list.child(pasts(s, look).key("pasts"));
    }
    for (wanted, name) in &record.asked {
        list = list.child(asked(s, look, wanted, name).key(format!("asked {}", wanted.id)).fold_glide(MOVE));
    }
    for (name, projects) in groups {
        if projects.is_empty() {
            continue;
        }
        let id = format!("group {name}");
        let open = s.open.contains(&id) == matches!(name, "Earlier" | "Hidden");
        list = list.child(fold(look, id, name, projects.len(), open));
        if open {
            for project in projects {
                let item = item(s, look, record, project, from, "projects").fold_glide(MOVE);
                list = list.child(item.transition(Transition::opacity()).transition_opacity_motion(FADE, FADE_FAST));
            }
        }
    }
    list
}

/// One project in a list: its sign, its name, and how much time went into it.
pub fn item(s: &State, look: &'static Look, record: &Record, project: &Arc<Project>, from: i64, list: &str) -> El {
    let kind = look.project(project);
    let picks = list != "home";
    let time = lately(record, project, from, &s.sieves[if picks { PROJECTS } else { HOME }]);
    let picked = picks && s.picked.contains(&project.key);
    let sign = if picked { icon(&icons::CHECK, 24.0).color(kind.tint.on) } else { icon(kind.icon, 24.0).color(kind.ink) };
    let (open, pick) = (project.key.clone(), project.key.clone());
    let line = row()
        .touched(format!("{list} {}", project.key))
        .role("button")
        .mx(-8.0)
        .px(8.0)
        .py(10.0)
        .min_h(48.0)
        .gap(16.0)
        .items_center()
        .radius(16.0)
        .fill(kind.tint.back.alpha(if picked { 1.0 } else { 0.0 }))
        .press(look.ink.alpha(0.07))
        .child(sign)
        .child(text(project.name.clone()).font(look::BODY_LARGE).color(look.ink).wrap().grow(1.0).flex_basis(0.0))
        .child(quiet(time, look))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if picks && !s.picked.is_empty() { s.pick(&open, tx) } else { s.show(Page::Project(open.clone())) }
        });
    if picks { line.on_long_press(move |s: &mut State, _, tx: &mut Tx| s.pick(&pick, tx)) } else { line }
}

/// The name of a group. A tap folds the group.
fn fold(look: &Look, id: String, name: &str, count: usize, open: bool) -> El {
    let words = if open { name.to_string() } else { about([name, &count.to_string()]) };
    row()
        .touched(id.clone())
        .role("button")
        .expanded(open)
        .mx(-8.0)
        .mt(8.0)
        .px(8.0)
        .min_h(48.0)
        .gap(6.0)
        .items_center()
        .radius(16.0)
        .press(look.ink.alpha(0.07))
        .child(quiet(words, look))
        .child(icon(&icons::CHEVRON_RIGHT, 18.0).color(look.muted).icon_rotation(if open { FRAC_PI_2 } else { 0.0 }).motion(MOVE_FAST))
        .on_press(move |s: &mut State, _: &mut Tx| s.turn(&id))
}

/// Three joined buttons for how far back the list looks.
fn pasts(s: &State, look: &'static Look) -> El {
    let mut all = row().w_full().gap(2.0).py(4.0);
    for (i, past) in Past::ALL.into_iter().enumerate() {
        let (key, on) = (past.name(), past == s.past);
        let inner = if s.touch.on(key) { 4.0 } else { 8.0 };
        let left = if on || i == 0 { 20.0 } else { inner };
        let right = if on || i == 2 { 20.0 } else { inner };
        let words = text(key).font(look::LABEL_LARGE).color(if on { look.on_pale } else { look.soft }).nowrap();
        all = all.child(
            row()
                .touched(key)
                .role("tab")
                .checked(on)
                .grow(1.0)
                .flex_basis(0.0)
                .h(40.0)
                .center()
                .corners([left, right, right, left])
                .fill(if on { look.pale } else { look.high })
                .press(look.ink.alpha(0.07))
                .motion(MOVE_FAST)
                .child(words)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.past = past;
                    tx.haptic(Haptic::Selection);
                }),
        );
    }
    all
}

/// A project that was asked for, while the computers look for what belongs to it.
fn asked(s: &State, look: &'static Look, wanted: &Wanted, name: &str) -> El {
    let id = wanted.id.clone();
    let words = col()
        .grow(1.0)
        .flex_basis(0.0)
        .child(text(name.to_string()).font(look::BODY_LARGE).color(look.ink).wrap().max_lines(2))
        .child(quiet("Your computers are looking for what belongs to it", look).wrap());
    let drop = round(s, look, "drop", "Don't make this project", &icons::CLOSE, false);
    row()
        .key(format!("asked {}", wanted.id))
        .py(4.0)
        .gap(16.0)
        .items_center()
        .child(el().size(24.0, 24.0).center().child(loader(s, look, 36.0)))
        .child(words)
        .child(drop.on_press(move |_: &mut State, _: &mut Tx| {
            let id = id.clone();
            base().act(move |store| store.drop_wanted(&id));
        }))
}

/// The page of a project: everything that was done for it, on one line that comes out of its mark.
pub fn one(s: &State, look: &'static Look, record: &Arc<Record>, project: &Arc<Project>) -> El {
    let today = day_of(s.now);
    let pieces = record.of(project);
    let week = since(pieces, begin(today - Duration::days(6)), None);
    let first = pieces.iter().map(|piece| piece.start).min().unwrap_or(s.now);
    let more = if week > 0 { format!("{} this week", duration(week)) } else { format!("{} since {}", duration(since(pieces, 0, None)), day_of(first).dated()) };
    let going = s.current().is_some_and(|now| pieces.iter().any(|piece| piece.id == now.id));
    let head = top(look, &look.project(project), Some(project), more, &project.about, going, None);
    let mut page = col().w_full().px(16.0).growth(folds()).child(head.key("top"));
    let mut groups: Vec<(String, Vec<Arc<Piece>>)> = Vec::new();
    for piece in pieces {
        let name = group(day_of(piece.steps[0].start), today);
        match groups.last_mut() {
            Some((last, some)) if *last == name => some.push(piece.clone()),
            _ => groups.push((name, vec![piece.clone()])),
        }
    }
    let open = record.waiting(project);
    if !open.is_empty() {
        page = page.child(heading(look, "Still open".into(), true).key("open"));
        let all = format!("open {}", project.key);
        let shown = if s.open.contains(&all) || open.len() <= OPEN + 1 { open.len() } else { OPEN };
        page = page.children(open[..shown].iter().map(|(task, step)| waits(look, task, step)));
        if shown < open.len() {
            let row = crate::timeline::more(look, format!("more {all}"), format!("{} more", open.len() - shown), move |s| s.turn(&all));
            page = page.child(row.ml(START - 8.0).child(branch(look, false)));
        }
    }
    let count = groups.len();
    for (i, (name, some)) in groups.into_iter().enumerate() {
        let short = format!("short {} {name}", project.key);
        page = page.child(heading(look, name.clone(), i == 0 && open.is_empty()).key(format!("when {name}")));
        let (long, few) = part(some);
        for (k, piece) in long.iter().enumerate() {
            let last = i + 1 == count && few.is_empty() && k + 1 == long.len();
            let title = brief(look, piece, spread(piece, today));
            page = page.child(twig(s, look, format!("p{}", piece.id), Some(&piece.id), last, title, || inside(s, look, record, piece, today)));
        }
        if !few.is_empty() {
            let steps: Vec<_> = few.iter().flat_map(|piece| &piece.steps).cloned().collect();
            let words = quiet(about([&format!("{} short things", few.len()), &duration(spent(&steps))]), look).pt(2.0).pb(6.0);
            page = page.child(twig(s, look, short, None, i + 1 == count, words, || {
                let moves: Vec<_> = few.iter().map(|piece| (&piece.moves[0], false)).collect();
                steps_of(s, look, record, &moves, today)
            }));
        }
    }
    page
}

/// The page of a piece of work: every step of it, day by day.
pub fn history(s: &State, look: &'static Look, record: &Arc<Record>, piece: &Arc<Piece>) -> El {
    let today = day_of(s.now);
    let who = differs(look, piece);
    let name = piece.project.as_ref().map_or("", |project| &project.name);
    let more = about([name, &format!("{} since {}", duration(piece.time), day_of(piece.start).dated())]);
    let going = s.current().is_some_and(|now| now.id == piece.id);
    let by = (!who).then(|| logos(look, &piece.steps, 3));
    let head = top(look, &look.piece(piece), piece.project.as_ref(), more, &piece.now, going, by);
    let mut page = col().w_full().px(16.0).growth(folds()).child(head.key("top"));
    let mut last = None;
    for (i, one) in piece.moves.iter().enumerate() {
        let day = day_of(one.start);
        if last.replace(day) != Some(day) {
            let name = if day >= today - Duration::days(1) { day.near(today) } else { day.dated() };
            page = page.child(heading(look, name, i == 0).key(format!("when {day}")));
        }
        let end = i + 1 == piece.moves.len();
        page = page.child(step(s, look, record, one, at(one.start), who).ml(START - 8.0).child(branch(look, end)));
    }
    page
}

/// The mark with the line coming out of it, and beside it how long it took and what it is about.
fn top(look: &Look, kind: &Kind, project: Option<&Arc<Project>>, more: String, about: &str, going: bool, by: Option<El>) -> El {
    let mut line = row().w_full().gap(10.0).items_start().child(quiet(more, look).wrap().grow(1.0).flex_basis(0.0));
    if let Some(by) = by {
        line = line.child(by.mt(2.0));
    }
    let mut words = col().w_full().min_h(42.0).justify_center().gap(4.0).child(line);
    if !about.is_empty() {
        words = words.child(text(about.to_string()).font(look::BODY).color(look.said()).wrap());
    }
    let drawn = shape(project.map(|project| project.number));
    el().w_full()
        .child(mark(kind, drawn, true, going).absolute(MARK, 14.0))
        .child(col().w_full().pl(START).pt(14.0).pb(18.0).child(words))
        .child(el().pin(Some(START), Some(0.0), Some(0.0), Some(0.0)).child(stem(look, 14.0 + 46.0)))
}

/// When what follows was done.
fn heading(look: &Look, name: String, first: bool) -> El {
    col()
        .ml(START)
        .pt(if first { 0.0 } else { 14.0 })
        .pb(2.0)
        .child(stem(look, 0.0))
        .child(text(name).font(look::BODY).color(look.soft).role("heading"))
}

/// How many of the open tasks a project shows at first.
const OPEN: usize = 4;

/// Something that was asked for and still waits. It leads to the chat it was asked for in.
fn waits(look: &'static Look, task: &Task, step: &Arc<Entry>) -> El {
    let step = step.clone();
    row()
        .key(format!("open {}", task.id))
        .role("button")
        .ml(START - 8.0)
        .mr(-8.0)
        .px(8.0)
        .py(7.0)
        .gap(10.0)
        .items_start()
        .radius(16.0)
        .press(look.ink.alpha(0.07))
        .child(tick(look, task, 18.0).mt(2.0))
        .child(text(task.text.clone()).font(look::BODY_LARGE).color(look.ink).wrap().grow(1.0).flex_basis(0.0))
        .child(branch(look, false))
        .on_press(move |s: &mut State, _: &mut Tx| s.read(&step))
}

/// Something on the line that a tap unfolds in its place.
fn twig(s: &State, look: &'static Look, id: String, piece: Option<&str>, last: bool, title: El, inside: impl FnOnce() -> El) -> El {
    let open = s.open.contains(&id);
    let picked = piece.is_some_and(|piece| s.picked.iter().any(|other| other == piece));
    let pick = piece.map(String::from);
    let (turned, held) = (id.clone(), pick.clone());
    let mut all = col()
        .touched(id)
        .role("button")
        .expanded(open)
        .ml(START - 8.0)
        .mr(-8.0)
        .px(8.0)
        .pt(10.0)
        .pb(4.0)
        .radius(16.0)
        .fill(look.card.alpha(if picked { 1.0 } else { 0.0 }))
        .press(look.ink.alpha(if open { 0.03 } else { 0.07 }))
        .fold_glide(MOVE)
        .child(title)
        .child(branch(look, last))
        .on_press(move |s: &mut State, tx: &mut Tx| match &pick {
            Some(piece) if !s.picked.is_empty() => s.pick(piece, tx),
            _ => s.turn(&turned),
        });
    if open {
        all = all.child(inside().key("inside").transition(Transition::opacity()).transition_motion(FADE, FADE_FAST));
    }
    match held {
        Some(piece) => all.on_long_press(move |s: &mut State, _, tx: &mut Tx| s.pick(&piece, tx)),
        None => all,
    }
}

fn inside(s: &State, look: &'static Look, record: &Arc<Record>, piece: &Arc<Piece>, today: NaiveDate) -> El {
    let mut all = col().w_full().pt(6.0).pb(8.0);
    if !piece.now.is_empty() {
        all = all.child(text(piece.now.clone()).font(look::BODY).color(look.said()).wrap().pb(4.0));
    }
    if piece.single() {
        all = all.children(crate::tasks::ticks(look, record, &piece.steps[0]));
        return all.child(origin(s, look, record, &piece.steps[0], false));
    }
    let who = differs(look, piece);
    let moves: Vec<_> = piece.moves.iter().take(5).map(|one| (one, who)).collect();
    all = all.child(steps_of(s, look, record, &moves, today));
    if piece.moves.len() > moves.len() {
        let id = piece.id.clone();
        all = all.child(more(look, format!("all {}", piece.id), format!("All {} steps", piece.moves.len()), move |s| s.show(Page::Piece(id.clone()))));
    }
    all
}

/// Steps on a thin line of their own, so that nobody takes them for the thing they belong to.
fn steps_of(s: &State, look: &'static Look, record: &Arc<Record>, moves: &[(&Move, bool)], today: NaiveDate) -> El {
    let mut all = col().w_full().pl(16.0).growth(folds());
    for (i, (one, who)) in moves.iter().enumerate() {
        // Every step carries its part of the line, so that the line grows with it.
        let (top, bottom) = (if i == 0 { 10.0 } else { 0.0 }, if i + 1 == moves.len() { 10.0 } else { 0.0 });
        let line = el().pin(Some(0.75 - 8.0), Some(top), None, Some(bottom)).w(1.5).fill(look.line);
        let day = day_of(one.start);
        let when = if day == today { at(one.start) } else { small(day, today) };
        all = all.child(step(s, look, record, one, when, *who).child(line));
    }
    all
}

/// Which part of the past a day is in.
fn group(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => "This week".into(),
        7..=13 => "Last week".into(),
        _ => day.month_name(today),
    }
}

/// A day, as shortly as it can be said.
fn small(day: NaiveDate, today: NaiveDate) -> String {
    if day > today - Duration::days(14) { day.slim() } else { day.brief() }
}

/// From when to when a piece of work went on.
fn spread(piece: &Piece, today: NaiveDate) -> String {
    let (from, to) = (day_of(piece.start), day_of(piece.steps[0].start));
    if from == to {
        if to >= today - Duration::days(1) { span(piece.start, piece.end) } else { small(to, today) }
    } else if from > today - Duration::days(14) {
        format!("{} – {}", from.slim(), to.slim())
    } else if (from.year(), from.month()) == (to.year(), to.month()) {
        format!("{} – {}", from.day(), to.brief())
    } else {
        format!("{} – {}", from.brief(), to.brief())
    }
}

/// The buttons beside the name of a project.
pub fn trail(s: &State, look: &Look, project: &Arc<Project>) -> El {
    let (pinned, pin, change) = (project.pinned, project.key.clone(), project.key.clone());
    let (words, picture): (&str, &'static Icon) = if pinned { ("Unpin", &icons::KEEP_OFF) } else { ("Pin", &icons::KEEP) };
    let pin: Act = Box::new(move |s, tx| {
        s.edit(&pin, |label| label.pinned = !pinned);
        tx.haptic(Haptic::Selection);
    });
    let change: Act = Box::new(move |s, _| s.ask(Sheet::Change(change.clone()), ""));
    twins(s, look, vec![("pin", words, picture, pin), ("change", "Change the project", &icons::MORE_HORIZ, change)])
}

impl State {
    /// Changes one project, or one computer.
    pub fn edit(&self, key: &str, change: impl Fn(&mut Label)) {
        let Some(record) = &self.record else { return };
        let new = record.label(key, change);
        base().act(move |store| store.label(&new));
    }

    /// Changes every project that is picked, and remembers how they were.
    fn edit_picked(&mut self, says: &str, tx: &mut Tx, change: impl Fn(&mut Label)) {
        let Some(record) = self.record.clone() else { return };
        let old: Vec<Label> = self.picked.iter().flat_map(|key| record.label(key, |_| ())).collect();
        let new: Vec<Label> = self.picked.iter().flat_map(|key| record.label(key, &change)).collect();
        base().act(move |store| store.label(&new));
        self.finish(
            says,
            move || {
                let old = old.clone();
                base().act(move |store| store.label(&old));
            },
            tx,
        );
    }

    /// Puts every piece of work that is picked somewhere else.
    pub fn move_picked(&mut self, says: String, tx: &mut Tx, change: impl Fn(&mut Place)) {
        let Some(record) = self.record.clone() else { return };
        let old: Vec<Place> = self.picked.iter().map(|id| record.place(id)).collect();
        let mut new = old.clone();
        new.iter_mut().for_each(change);
        base().act(move |store| store.place(&new));
        self.finish(
            says,
            move || {
                let old = old.clone();
                base().act(move |store| store.place(&old));
            },
            tx,
        );
    }

    /// Makes one of everything that is picked. The one that took the most time keeps its name.
    fn join_picked(&mut self, tx: &mut Tx) {
        let Some(record) = self.record.clone() else { return };
        if self.pile.is_empty() {
            let time = |key: &&String| record.projects.iter().find(|project| project.key == **key).map_or(0, |project| since(record.of(project), 0, None));
            let Some(lead) = self.picked.iter().max_by_key(time).cloned() else { return };
            self.edit_picked("Put together", tx, |label| {
                if label.project != lead {
                    label.same = lead.clone();
                }
            });
        } else {
            let time = |id: &&String| record.piece(id).map_or(0, |piece| piece.time);
            let Some(lead) = self.picked.iter().max_by_key(time).cloned() else { return };
            self.move_picked("Put together".into(), tx, |place| {
                if place.work != lead {
                    place.same = lead.clone();
                }
            });
        }
    }
}

/// What can be done with everything that is picked. It takes the place of the bar at the foot.
pub fn tools(s: &State, look: &'static Look, room: Room, record: &Record) -> El {
    row().pin(Some(0.0), None, Some(0.0), Some(room.below + 4.0)).justify_center().child(pickings(s, look, record))
}

fn pickings(s: &State, look: &'static Look, record: &Record) -> El {
    let all = row().h(64.0).px(6.0).items_center().motion(MOVE).afloat(look).radius(32.0).child(pane(look, 32.0));
    if let Some(done) = &s.done {
        let undo = done.undo.clone();
        let button = row().touched("undo").role("button").h(48.0).px(16.0).center().radius(24.0).press(look.ink.alpha(0.07));
        return all.key("done").child(text(done.says.clone()).font(look::TITLE).color(look.ink).pl(14.0).pr(4.0)).child(
            button.child(text("Undo").font(look::LABEL_LARGE).color(look.primary)).on_press(move |s: &mut State, _: &mut Tx| {
                undo();
                s.done = None;
            }),
        );
    }
    let mut all = all
        .key("tools")
        .child(tool(look, "close", &icons::CLOSE, |s, _| s.picked.clear()))
        .child(text(s.picked.len().to_string()).font(look::TITLE).color(look.ink).pr(6.0).label(format!("{} picked", s.picked.len())));
    if s.pile.is_empty() {
        let picked = |yes: fn(&Project) -> bool| record.projects.iter().filter(|project| s.picked.contains(&project.key)).all(|project| yes(project));
        let (pinned, hidden) = (picked(|project| project.pinned), picked(|project| project.hidden));
        all = all
            .child(if pinned {
                tool(look, "Unpin", &icons::KEEP_OFF, |s, tx| s.edit_picked("Unpinned", tx, |label| label.pinned = false))
            } else {
                tool(look, "Pin", &icons::KEEP, |s, tx| s.edit_picked("Pinned", tx, |label| label.pinned = true))
            })
            .child(if hidden {
                tool(look, "Show", &icons::VISIBILITY, |s, tx| s.edit_picked("Back in the list", tx, |label| label.hidden = false))
            } else {
                tool(look, "Hide", &icons::VISIBILITY_OFF, |s, tx| s.edit_picked("Hidden", tx, |label| label.hidden = true))
            });
    } else {
        all = all.child(tool(look, "Move", &icons::DRIVE_FILE_MOVE, |s, _| s.ask(Sheet::Goal, "")));
    }
    if s.picked.len() > 1 {
        all = all.child(tool(look, "Join", &icons::MERGE, |s, tx| s.join_picked(tx)));
    }
    all
}

/// One thing that can be done: a picture with its word below. The one that lets go has no word.
fn tool(look: &'static Look, name: &'static str, picture: &'static Icon, act: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    let mut all = col()
        .touched(format!("tool {name}"))
        .role("button")
        .h(52.0)
        .center()
        .radius(26.0)
        .press(look.ink.alpha(0.07))
        .child(icon(picture, 24.0).color(look.ink))
        .on_press(act);
    if name == "close" {
        all = all.w(52.0).label("Let go");
    } else {
        all = all.min_w(60.0).px(8.0).gap(1.0).child(text(name).font(look::LABEL).color(look.ink));
    }
    all
}
