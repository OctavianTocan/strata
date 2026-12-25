//! The computers whose entries this phone shows: how each one is doing, its own face, and adding or removing one.

use std::f32::consts::PI;
use std::sync::Arc;
use rune::time::Instant;
use std::time::Duration;

use rune::{Align, El, Icon, Tx, col, icon, row, text};

use crate::base::base;
use crate::feel::{Feel, Held, MOVE, MOVE_FAST, Press, badge, hold, pair, part, swap};
use crate::icons;
use crate::look::{self, Look, Tint, ago};
use crate::meet::{self, HOW};
use crate::record::Record;
use crate::state::{Sheet, State};
use crate::store::Host;

/// How long a removed computer can be brought back.
const BACK: Duration = Duration::from_secs(5);

/// What a computer's own name, icon and colour are kept under.
pub fn key(id: &str) -> String {
    format!("host:{id}")
}

/// A computer's picture and colour: its own ones, or a laptop that is warm while it is connected.
pub fn face(s: &State, look: &Look, record: &Record, id: &str) -> (&'static Icon, Tint) {
    let label = record.host(id);
    let plain = if s.lines.connected.contains(id) { 0 } else { 9 };
    (icons::project(&label.icon).unwrap_or(&icons::LAPTOP_MAC), look.hue(if label.color < 0 { plain } else { label.color }))
}

pub fn computers(s: &State, look: &'static Look, record: &Arc<Record>) -> El {
    let count = record.hosts.len() + 1;
    let add = row()
        .touched("add a computer")
        .role("button")
        .w_full()
        .items_center()
        .gap(14.0)
        .py(13.0)
        .pl(14.0)
        .pr(16.0)
        .corners(part(count - 1, count, 20.0))
        .fill(look.card)
        .child(badge(Tint { back: look.pale, on: look.on_pale, line: look.pale }, icon(&icons::ADD, 20.0).color(look.on_pale)))
        .child(text("Add a computer").font(look::TITLE).color(look.ink))
        .on_press(meet::add);
    col()
        .w_full()
        .px(16.0)
        .pt(20.0)
        .gap(2.0)
        .children(record.hosts.iter().enumerate().map(|(i, host)| item(s, look, record, host, (i, count))))
        .child(add)
        .children(HOW.either.then(|| meet::other(s, look).w_full().mt(6.0)))
        .child(text(format!("Strata {}", base().start.version)).font(look::BODY_SMALL).color(look.soft).align(Align::Center).w_full().mt(14.0))
}

fn item(s: &State, look: &'static Look, record: &Record, host: &Host, (i, count): (usize, usize)) -> El {
    let id = host.id.clone();
    let line = format!("computer {id}");
    let gone = s.leaving.as_ref().is_some_and(|(leaving, _)| *leaving == id);
    let open = s.open.contains(&line) && !gone;
    let name = record.computer(&id);
    let (state, words, color) = if gone {
        ("gone", "Removed".to_string(), look.soft)
    } else if s.lines.refused.contains(&id) {
        ("refused", format!("No longer knows this {}", HOW.place), look.soft)
    } else if s.lines.connected.contains(&id) {
        ("connected", "Connected".into(), look.primary)
    } else if host.seen == 0 {
        ("new", "Not connected yet".into(), look.soft)
    } else {
        ("seen", format!("Seen {}", ago(host.seen, s.now)), look.soft)
    };
    let (picture, tint) = face(s, look, record, &id);
    let trouble = host.trouble.iter().filter(|_| !gone).map(|words| text(words.clone()).font(look::BODY).color(look.error).wrap());
    let below = col()
        .gap(2.0)
        .child(swap(state, 1.0, text(words).font(look::BODY).color(color)))
        .children(trouble);
    let trail = if gone {
        text("Undo").font(look::LABEL_LARGE).color(look.primary).px(12.0).py(12.0).touched("undo").role("button").on_press(|s: &mut State, _: &mut Tx| s.leaving = None)
    } else {
        icon(&icons::KEYBOARD_ARROW_DOWN, 24.0).color(look.soft).rotate(if open { PI } else { 0.0 }).rotate_motion(MOVE_FAST)
    };
    let mut head = row()
        .w_full()
        .items_center()
        .gap(14.0)
        .py(13.0)
        .pl(14.0)
        .pr(16.0)
        .child(badge(tint, icon(picture, 20.0).color(tint.on)))
        // A long name may break after each of its hyphens.
        .child(pair(text(name.replace('-', "-\u{200b}")).font(look::TITLE).color(look.ink).wrap(), Some(below)))
        .child(trail);
    let on = s.touch.on(&line);
    if !gone {
        let line = line.clone();
        head = head.touched(line.clone()).role("button").label(format!("{name}, show more")).expanded(open).on_press(move |s: &mut State, _: &mut Tx| {
            let open = s.open.remove(&line);
            s.open.retain(|other| !other.starts_with("computer "));
            if !open {
                s.open.insert(line.clone());
            }
        });
    }
    let change = {
        let (id, name) = (id.clone(), name.clone());
        row()
            .touched("face")
            .role("button")
            .w_full()
            .min_h(44.0)
            .gap(8.0)
            .center()
            .radius(22.0)
            .fill(look.pale)
            .child(icon(&icons::PALETTE, 18.0).color(look.on_pale))
            .child(text("Name, icon and colour").font(look::LABEL_LARGE).color(look.on_pale))
            .on_press(move |s: &mut State, _: &mut Tx| s.ask(Sheet::Change(key(&id)), &name))
    };
    let remove = hold(s, look, "remove", ("Hold to remove", "Keep holding to remove"), &icons::DELETE).on_held("remove", move |s: &mut State, tx: &mut Tx| {
        s.leave();
        s.leaving = Some((id.clone(), Instant::now() + BACK));
        s.open.remove(&line);
        tx.wake_after(BACK);
    });
    let more = col().w_full().px(14.0).pb(14.0).gap(8.0).child(change).child(remove);
    let edge = part(i, count, 20.0);
    col()
        .key(host.id.clone())
        .w_full()
        .corners(edge)
        .fill(look.card)
        .child(head.ink(look.ink, 64.0).corners(if on { [20.0; 4] } else if open { [edge[0], edge[1], 0.0, 0.0] } else { edge }))
        .child(col().w_full().child(more).animated_height_auto(open, MOVE))
}

impl State {
    /// Forgets the computer that was removed and can no longer be brought back.
    pub fn leave(&mut self) {
        if let Some((id, _)) = self.leaving.take() {
            base().act(move |store| store.forget(&id));
        }
    }
}
