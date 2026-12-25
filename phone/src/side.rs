//! The sidebar: the projects, what was worked on last, and a search through both.

use std::cmp::Reverse;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;
use rune::time::Instant;
use std::time::Duration;

use chrono::Utc;
use rune::{Anim, BackGestureEvent, Drag, El, EnterKeyHint, Haptic, Icon, ImpactStrength, Phase, ScrollPos, ScrollSpec, Transition, Tx, col, el, icon, row, text, text_input};

use crate::feel::{Feel, MOVE, MOVE_FAST, Press, about, pane, quiet, round, swift};
use crate::find::{Found, Words};
use crate::frame::{LOOSE, Room, layer};
use crate::icons;
use crate::look::{self, Look};
use crate::projects::Past;
use crate::record::{Piece, Project, Record, day_of};
use crate::search::line;
use crate::state::{Page, Sheet, State};

/// The lists in it.
pub const LIST: &str = "side list";
const FOUND: &str = "side found";

/// How the sidebar stands.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Shelf {
    #[default]
    Away,
    /// A finger has it, and took it from here.
    Held(f32),
    Open,
    /// On its way out, until then.
    Leaving(Instant),
}

/// How long it takes to leave.
const WAY: Duration = Duration::from_millis(250);
/// Its ground goes on to the left, as it swings a little too far when it comes in.
const BEYOND: f32 = 40.0;
/// How far down its heading reaches.
const TOP: f32 = 56.0;
const ROW: f32 = 48.0;
const BUTTON: f32 = 44.0;
/// How much of what was worked on last shows at first, and how much more with each tap.
const LEAST: usize = 12;
const MORE: usize = 24;
/// How much smaller the pages get behind it.
const BACK: f32 = 0.07;
/// A finger this fast, in points a second, decides alone.
const FAST: f32 = 270.0;

fn wide(width: f32) -> f32 {
    (width * 0.87).min(360.0)
}

/// A layer that ends where the sidebar begins, as nothing of it is seen beneath the sidebar.
fn cover(s: &State) -> El {
    el().pin(Some(-LOOSE), Some(0.0), Some(0.0), Some(0.0)).live_offset(s.glide.shelf.there.smooth_with(s.side.way()))
}

/// It is darker around the pages than on them, once they are smaller.
pub fn behind(s: &State, look: &Look) -> El {
    cover(s).key("side behind").transition(Transition::none()).fill(look.scrim).live_opacity(s.glide.side.smooth_with(s.side.way())).inert().a11y_hidden()
}

/// The shade over the pages, and the sidebar.
pub fn side(s: &State, look: &'static Look, room: Room, typing: f32, record: &Arc<Record>) -> [El; 2] {
    let wide = wide(room.width);
    if s.side == Shelf::Open && s.glide.shelf.there.get()[0] != wide {
        // The window has another width now.
        s.glide.shelf.set([wide, 0.0]);
    }
    let reach = |part: El| {
        let part = part.on_drag(|s: &mut State, drag: &mut Drag, tx: &mut Tx| s.pull(drag, tx)).claims_drag_axis(true);
        if s.side.here() { part } else { part.inert().a11y_hidden() }
    };
    let shade = cover(s)
        .key("side shade")
        .transition(Transition::none())
        .fill(look.scrim)
        .live_opacity(s.glide.side.smooth_with(s.side.way()))
        .role("button")
        .label("Close")
        .on_press(|s: &mut State, tx: &mut Tx| s.shelve(false, tx));
    let below = typing.max(room.below);
    let (key, list) = match &s.seek {
        Some(seek) if !seek.text.trim().is_empty() => (FOUND, found(s, look, record, &seek.text)),
        _ => (LIST, groups(s, look, record)),
    };
    let head = row()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(room.top + TOP)
        .pt(room.top + 6.0)
        .pl(24.0)
        .pr(16.0)
        .items_start()
        .child(el().grow(1.0).h(BUTTON).center_y().child(text("Strata").font(look::HEAD).color(look.ink).role("heading")))
        .child(round(s, look, "tune", "Your own words", &icons::TUNE, false).on_press({
            let wish = record.wish.text.clone();
            move |s: &mut State, tx: &mut Tx| {
                s.shelve(false, tx);
                s.ask(Sheet::Words, &wish);
            }
        }));
    let clear = look.ground.alpha(0.0);
    let panel = el()
        .key("side")
        .transition(Transition::none())
        .pin(Some(-wide), Some(0.0), None, Some(0.0))
        .w(wide)
        .live_offset(s.glide.shelf.there.smooth_with(s.side.way()))
        .child(el().pin(Some(-BEYOND), Some(0.0), Some(0.0), Some(0.0)).corners([0.0, LOOSE, LOOSE, 0.0]).fill(look.ground))
        .child(
            col().key(key)
                .pin(Some(0.0), Some(room.top + TOP), Some(0.0), Some(0.0))
                .scroll(ScrollSpec::default())
                .on_scroll_offset_state(move |s: &mut State, at: ScrollPos, tx: &mut Tx| {
                    s.brake.on(key, &at, tx);
                    tx.live_only();
                })
                .child(list.w_full().px(16.0).pt(6.0).pb(below + 96.0)),
        )
        .child(head)
        .child(el().pin(Some(0.0), Some(room.top + TOP), Some(0.0), None).h(12.0).gradient(look.ground, clear).inert())
        .child(
            el().pin(Some(0.0), None, Some(0.0), Some(0.0))
                .h(below + 92.0)
                .corners([0.0, 0.0, LOOSE, 0.0])
                .linear_gradient(std::f32::consts::PI, vec![(0.0, clear), (0.36, look.ground.alpha(0.92)), (0.5, look.ground), (1.0, look.ground)])
                .inert(),
        )
        .child(foot(s, look).pin(Some(16.0), None, Some(16.0), Some(below + 16.0)));
    let panel = if s.side != Shelf::Open {
        panel
    } else {
        panel.on_back_gesture(|s: &mut State, event: BackGestureEvent, tx: &mut Tx| {
                match event {
                    BackGestureEvent::Started { .. } => {}
                    BackGestureEvent::Progressed { progress, .. } if s.seek.is_none() => s.lay(1.0 - 0.2 * progress),
                    BackGestureEvent::Progressed { .. } => {}
                    BackGestureEvent::Cancelled => s.shelve(true, tx),
                    BackGestureEvent::Committed => drop(s.back(tx)),
                }
                true
            })
    };
    [reach(shade), reach(panel)]
}

/// The projects that matter now, and below them what was worked on last.
fn groups(s: &State, look: &'static Look, record: &Arc<Record>) -> El {
    let here: Vec<&Arc<Project>> = record.projects.iter().filter(|project| !project.hidden).collect();
    let pinned: Vec<_> = here.iter().copied().filter(|project| project.pinned).collect();
    let (title, projects) = if pinned.is_empty() {
        let from = Past::Week.from(day_of(s.now));
        let lately = here.into_iter().filter(|project| record.of(project).first().is_some_and(|piece| piece.end > from));
        ("This week", lately.take(6).collect())
    } else {
        ("Pinned", pinned)
    };
    let mut latest: Vec<&Arc<Piece>> = record.pieces.iter().filter(|piece| piece.said).collect();
    latest.sort_by_key(|piece| Reverse(piece.end));
    let shown = LEAST + s.many;
    let mut pieces: Vec<El> = latest.iter().take(shown).map(|piece| of_piece(look, &Words::NONE, piece, None)).collect();
    if latest.len() > shown {
        pieces.push(more(look));
    }
    let mut list = col();
    if !projects.is_empty() {
        list = list.child(group(s, look, title, "side projects", projects.into_iter().map(|project| of_project(look, &Words::NONE, project)).collect())).child(el().h(20.0));
    }
    if !pieces.is_empty() {
        list = list.child(group(s, look, "Recent", "side latest", pieces));
    }
    list
}

/// A group of rows under its name, which folds them.
fn group(s: &State, look: &Look, name: &str, key: &'static str, rows: Vec<El>) -> El {
    let open = !s.open.contains(key);
    let head = row()
        .key(key)
        .role("button")
        .label(format!("{} {name}", if open { "Fold" } else { "Unfold" }))
        .expanded(open)
        .h(ROW)
        .px(8.0)
        .center_y()
        .radius(16.0)
        .ink(look.ink, ROW)
        .on_press(move |s: &mut State, _: &mut Tx| s.turn(key))
        .child(quiet(name, look).grow(1.0))
        .child(el().size(24.0, 24.0).center().child(icon(&icons::CHEVRON_RIGHT, 20.0).color(look.soft).rotate(if open { -FRAC_PI_2 } else { FRAC_PI_2 }).rotate_motion(MOVE_FAST)));
    col().child(head).child(col().w_full().children(rows).animated_height_auto(open, MOVE))
}

fn of_project(look: &'static Look, words: &Words, project: &Arc<Project>) -> El {
    let kind = look.project(project);
    let key = project.key.clone();
    line(look, words, Some(icon(kind.icon, 24.0).color(kind.ink)), &project.name, None, None).key(format!("side {key}")).on_press(move |s: &mut State, tx: &mut Tx| {
        s.shelve(false, tx);
        s.show(Page::Project(key.clone()));
    })
}

/// A piece of work, with what the search found it by. The small icon at the end tells what it belongs to.
fn of_piece(look: &'static Look, words: &Words, piece: &Arc<Piece>, by: Option<&str>) -> El {
    let to = piece.clone();
    let sign = el().size(24.0, 24.0).center().child(icon(look.piece(piece).icon, 18.0).color(look.muted));
    line(look, words, None, &piece.name, by, Some(sign)).key(format!("side {}", piece.id)).on_press(move |s: &mut State, tx: &mut Tx| {
        s.shelve(false, tx);
        s.visit(&to, tx);
    })
}

/// What the search finds: projects first, then work by its name or by one of its steps.
fn found(s: &State, look: &'static Look, record: &Arc<Record>, words: &str) -> El {
    let words = &Words::new(words);
    let Found { projects, pieces } = record.find(words);
    if projects.is_empty() && pieces.is_empty() {
        return col().child(quiet("Nothing with these words", look).px(8.0).py(14.0));
    }
    let shown = LEAST + s.many;
    col()
        .children(projects.into_iter().map(|project| of_project(look, words, project)))
        .children(pieces.iter().take(shown).map(|(piece, by)| of_piece(look, words, piece, by.as_deref())))
        .children((pieces.len() > shown).then(|| more(look)))
}

/// Shows more of a long list.
fn more(look: &Look) -> El {
    row()
        .key("side more")
        .role("button")
        .label("Show more")
        .h(ROW)
        .px(8.0)
        .center_y()
        .radius(16.0)
        .ink(look.ink, ROW)
        .on_press(|s: &mut State, _: &mut Tx| s.many += MORE)
        .child(text("Show more").font(look::BODY_LARGE).color(look.soft))
}

/// The search, between the way to the computers and the one to a new project. It takes their place while the person types.
fn foot(s: &State, look: &Look) -> El {
    let asking = s.seek.is_some();
    let beside = |button: El, first: bool| {
        let part = row()
            .h(BUTTON)
            .animated_width(if asking { 0.0 } else { BUTTON + 8.0 }, swift(0.25))
            .opacity(if asking { 0.0 } else { 1.0 })
            .opacity_motion(swift(0.25))
            .scale(if asking { 0.6 } else { 1.0 })
            .scale_motion(swift(0.25))
            .child(button);
        let part = if first { part } else { part.justify_end() };
        if asking { part.inert().a11y_hidden() } else { part }
    };
    let on = s.touch.on("side computers");
    let computers = el()
        .touched("side computers")
        .role("button")
        .label("Computers")
        .size(BUTTON, BUTTON)
        .center()
        .radius(if on { 14.0 } else { BUTTON / 2.0 })
        .motion(MOVE_FAST)
        .child(pane(look, if on { 14.0 } else { BUTTON / 2.0 }))
        .child(icon(&icons::LAPTOP_MAC, 22.0).color(look.ink))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.shelve(false, tx);
            s.show(Page::Computers);
        });
    let on = s.touch.on("side new");
    let new = el()
        .touched("side new")
        .role("button")
        .label("New project")
        .size(BUTTON, BUTTON)
        .center()
        .radius(if on { 14.0 } else { BUTTON / 2.0 })
        .fill(if on { look.deep } else { look.primary })
        .motion(MOVE_FAST)
        .child(icon(&icons::ADD, 24.0).color(look.on_primary))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.shelve(false, tx);
            s.ask(Sheet::New, "");
        });
    let mut pill = row().key("side search").grow(1.0).h(BUTTON).pl(20.0).pr(4.0).gap(10.0).center_y().radius(BUTTON / 2.0).child(pane(look, BUTTON / 2.0));
    pill = match &s.seek {
        Some(seek) => pill
            .child(
                text_input(seek, look::BODY_LARGE)
                    .key("side field")
                    .label("Search")
                    .placeholder("Search", look.soft)
                    .color(look.ink)
                    .caret_color(look.primary).selection_color(look.primary.alpha(0.28))
                    .grow(1.0)
                    .single_line()
                    .enter_key_hint(EnterKeyHint::Search)
                    .on_edit_opt(|s: &mut State| {
                        s.many = 0;
                        s.seek.as_mut()
                    })
                    .on_mount(|_: &mut State, tx: &mut Tx| tx.focus_when_shown("side field", false)),
            )
            .child(
                el().key("side stop")
                    .role("button")
                    .label("Stop searching")
                    .size(40.0, 40.0)
                    .center()
                    .radius(20.0)
                    .ink(look.ink, 40.0)
                    .on_press(|s: &mut State, _: &mut Tx| s.seek = None)
                    .child(icon(&icons::CLOSE, 20.0).color(look.soft)),
            ),
        None => pill
            .role("button")
            .label("Search")
            .on_press(|s: &mut State, _: &mut Tx| {
                s.many = 0;
                s.seek = Some(rune::TextEdit::new(""));
            })
            .child(text("Search").font(look::BODY_LARGE).color(look.soft)),
    };
    row().h(BUTTON).child(beside(computers, true)).child(pill).child(beside(new, false))
}

impl Shelf {
    /// It is in, or a finger has it.
    pub fn here(self) -> bool {
        matches!(self, Self::Open | Self::Held(_))
    }

    /// It swings in, and leaves without a swing.
    pub fn way(self) -> Anim {
        if self.here() { MOVE.into() } else { swift(WAY.as_secs_f32()) }
    }
}

impl State {
    /// Brings the sidebar in, or sends it out.
    pub fn shelve(&mut self, open: bool, tx: &mut Tx) {
        let wide = wide(self.width.get());
        let part = open as u8 as f32;
        self.glide.side.set(part);
        self.glide.shelf.set([wide * part, 0.0]);
        self.glide.back.set(1.0 - BACK * part);
        if open {
            if self.side != Shelf::Open {
                tx.haptic(Haptic::Impact(ImpactStrength::Light));
            }
            self.side = Shelf::Open;
        } else {
            self.side = Shelf::Leaving(Instant::now() + WAY);
            tx.wake_after(WAY);
        }
    }

    /// Puts the sidebar in its place under a finger: 0 is away, 1 is all of it.
    fn lay(&self, part: f32) {
        self.glide.side.snap(part);
        self.glide.shelf.snap([wide(self.width.get()) * part, 0.0]);
        self.glide.back.snap(1.0 - BACK * part);
    }

    /// It gives way a little while a finger is going back.
    pub fn lean(&self, part: f32) {
        self.lay(1.0 - 0.2 * part);
    }

    /// A finger takes the sidebar along.
    pub fn pull(&mut self, drag: &Drag, tx: &mut Tx) {
        let along = drag.dx / wide(self.width.get());
        match (drag.phase, self.side) {
            (Phase::Down, _) => self.speed.reset(),
            (Phase::Move, side) => {
                self.speed.add(Utc::now().timestamp_micros() as f64 / 1e6, drag.dx);
                let from = match side {
                    Shelf::Held(from) => from,
                    Shelf::Open => 1.0 - along,
                    _ => -along,
                };
                self.lay((from + along).clamp(0.0, 1.0));
                if side == Shelf::Held(from) {
                    tx.live_only();
                }
                self.side = Shelf::Held(from);
            }
            (Phase::Up, Shelf::Held(from)) => {
                let speed = self.speed.velocity();
                // Rune ends the gesture this way when something else takes the finger.
                let open = if drag.cancelled() { from > 0.5 } else { speed > FAST || speed > -FAST && from + along > 0.5 };
                self.shelve(open, tx);
            }
            (Phase::Up, _) => {}
        }
    }

    /// The sidebar has left.
    pub fn left(&mut self) -> bool {
        let gone = matches!(self.side, Shelf::Leaving(until) if Instant::now() >= until);
        if gone {
            self.side = Shelf::Away;
            self.seek = None;
            self.many = 0;
        }
        gone
    }
}
