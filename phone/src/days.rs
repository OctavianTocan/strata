//! The calendar of the timeline. It grows out of the name of the month, and a tap on a day goes there.

use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, PI};
use rune::time::Instant;
use std::time::Duration;

use chrono::{Datelike, Days, Months, NaiveDate};
use rune::{Color, El, Haptic, Icon, ImpactStrength, Live, ScrollPos, ScrollSnapAlign, ScrollSnapAxis, ScrollSnapStop, ScrollSnapType, ScrollSource, ScrollSpec, Tx, col, el, icon, row, text};

use crate::base::base;
use crate::feel::{MOVE, MOVE_FAST, Press, pane, round, swift};
use crate::frame::{Room, layer};
use crate::icons;
use crate::look::{self, Dated, Look};
use crate::record::{Record, day_of};
use crate::side::Shelf;
use crate::state::{LISTS, SMALL, State, TIMELINE};

const MONTHS: &str = "months";
const ROUND: f32 = 31.0;
/// Where the weeks begin, below the name of the month.
const TOP: f32 = 104.0;
/// How long it takes to fold together.
const FOLD: Duration = Duration::from_millis(340);

/// How far it has grown out of the name of the month.
pub struct Grow {
    place: Live<[f32; 2]>,
    /// What is in it stands still while more of it shows.
    inner: Live<[f32; 2]>,
    wide: Live<f32>,
    tall: Live<f32>,
    name: Live<[f32; 2]>,
    size: Live<f32>,
    seen: Live<f32>,
    late: Live<f32>,
    turn: Live<f32>,
}

impl Default for Grow {
    fn default() -> Self {
        let (none, one) = (|| Live::new([0.0, 0.0]), |value| Live::new(value));
        Self { place: none(), inner: none(), wide: one(220.0), tall: one(48.0), name: none(), size: one(1.0), seen: one(0.0), late: one(0.0), turn: one(-FRAC_PI_2) }
    }
}

impl Grow {
    /// Around the name of the month, which is at `name` and as large as `size`.
    fn fold(&self, name: [f32; 2], size: f32, now: bool) {
        self.put([name[0], TOP - 43.0 + name[1]], [220.0, 48.0], name, size, 0.0, now);
    }

    fn put(&self, place: [f32; 2], room: [f32; 2], name: [f32; 2], size: f32, open: f32, now: bool) {
        let one = |live: &Live<f32>, to| if now { live.snap(to) } else { live.set(to) };
        let two = |live: &Live<[f32; 2]>, to| if now { live.snap(to) } else { live.set(to) };
        two(&self.place, place);
        two(&self.inner, [-place[0], -place[1]]);
        one(&self.wide, room[0]);
        one(&self.tall, room[1]);
        two(&self.name, name);
        one(&self.size, size);
        one(&self.seen, open);
        one(&self.late, open);
        one(&self.turn, FRAC_PI_2 * (open - 1.0));
    }
}

/// The months from the oldest day to today.
#[derive(Clone, Copy)]
struct Span {
    first: NaiveDate,
    count: usize,
}

impl Span {
    fn of(record: &Record, today: NaiveDate) -> Self {
        let first = record.days.last().map_or(today, |day| day.day.min(today));
        let first = first.with_day(1).unwrap_or(first);
        let mut all = Self { first, count: 1 };
        all.count = all.at(today) + 1;
        all
    }

    fn at(self, day: NaiveDate) -> usize {
        let count = |day: NaiveDate| day.year() * 12 + day.month0() as i32;
        (count(day) - count(self.first)).max(0) as usize
    }

    fn month(self, i: usize) -> NaiveDate {
        self.first + Months::new(i as u32)
    }

    fn weeks(self, i: usize, week: u32) -> usize {
        let first = self.month(i.min(self.count - 1));
        let days = (first + Months::new(1) - first).num_days() as usize;
        (ahead(first, week) + days).div_ceil(7)
    }
}

/// The days of the week before the first one of a month.
fn ahead(first: NaiveDate, week: u32) -> usize {
    ((Datelike::weekday(&first).num_days_from_monday() + 7 - week % 7) % 7) as usize
}

pub fn days(s: &State, look: &'static Look, room: Room, record: &Record) -> Option<El> {
    if s.days == Shelf::Away {
        return None;
    }
    let (open, today, week) = (s.days.here(), day_of(s.now), base().start.week);
    let here = s.month.unwrap_or(today);
    let span = Span::of(record, today);
    let wide = (room.width - 2.0 * (room.side - 8.0)).min(396.0);
    let most = room.height - room.top - 4.0;
    let tall = move |weeks: f32| (TOP + 52.0 + 48.0 * weeks).min(most);
    let now = s.turned.min(span.count - 1);
    let has: HashSet<NaiveDate> = record.days.iter().map(|day| day.day).collect();

    let mut months = row()
        .key(MONTHS)
        .absolute(0.0, TOP)
        .size(wide, tall(6.0) - TOP)
        .scroll_x()
        .scroll_snap_type(ScrollSnapType::Mandatory(ScrollSnapAxis::X))
        .on_mount(move |s: &mut State, tx: &mut Tx| {
            tx.scroll_to_instant(MONTHS, wide * now as f32, 0.0);
            s.glide.days.put([0.0, 0.0], [wide, tall(span.weeks(now, week) as f32)], [0.0, 0.0], 1.0, 1.0, false);
        })
        .on_scroll_offset_state(move |s: &mut State, at: ScrollPos, tx: &mut Tx| {
            if matches!(at.source, ScrollSource::None | ScrollSource::Programmatic) || !s.days.here() {
                tx.live_only();
                return;
            }
            // The panel is as tall as the month under the finger.
            let part = (at.offset[0] / wide).clamp(0.0, (span.count - 1) as f32);
            let (one, other) = (span.weeks(part as usize, week) as f32, span.weeks(part as usize + 1, week) as f32);
            s.glide.days.tall.snap(tall(one + (other - one) * part.fract()));
            let next = part.round() as usize;
            if next == s.turned {
                tx.live_only();
            } else {
                s.turned = next;
                tx.haptic(Haptic::Selection);
            }
        });
    for i in 0..span.count {
        let near = i.abs_diff(now) < 2;
        months = months.child(
            el().key(format!("month {i}"))
                .size(wide, tall(6.0) - TOP)
                .scroll_snap_align(ScrollSnapAlign::Start)
                .scroll_snap_stop(ScrollSnapStop::Always)
                .children(near.then(|| {
                    let month = month(s, look, span.month(i), week, here, &has);
                    // On a low window the last weeks lie below its edge.
                    if TOP + 52.0 + 48.0 * 6.0 > most { col().key(format!("low month {i}")).w_full().h_full().scroll(ScrollSpec::default()).child(month) } else { month }
                })),
        );
    }

    let grow = &s.glide.days;
    let (slow, fast) = if open { (swift(0.3), swift(0.08)) } else { (swift(0.12), swift(0.3)) };
    let panel = el()
        .absolute(room.side - 8.0, room.top - 4.0)
        .live_offset(grow.place.smooth_with(MOVE))
        .live_width(grow.wide.smooth_with(MOVE))
        .live_height(grow.tall.smooth_with(MOVE))
        .child(layer().radius(ROUND).shadow(16.0, 40.0, Color::BLACK.alpha(0.3)).shadow_outside().live_opacity(grow.seen.smooth_with(fast)))
        .child(
            layer()
                .clip_rounded(ROUND)
                .child(pane(look, ROUND).live_opacity(grow.seen.smooth_with(fast)))
                .child(layer().fill(look.sheet).live_opacity(grow.seen.smooth_with(fast)))
                .child(el().absolute(0.0, 0.0).size(wide, tall(6.0)).live_offset(grow.inner.smooth_with(MOVE)).child(months.live_opacity(grow.late.smooth_with(slow)))),
        );

    let shown = if open { span.month(now) } else { here };
    let title = name(look, shown, today)
        .touched("fold name")
        .label("Close")
        .absolute(room.side, room.top + 63.0)
        .live_offset(grow.name.smooth_with(MOVE))
        .live_scale(grow.size.smooth_with(MOVE))
        .child(icon(&icons::KEYBOARD_ARROW_DOWN, 28.0).color(look.soft).rotate(if open { PI } else { 0.0 }).rotate_motion(MOVE).motion(MOVE_FAST))
        .on_press(|s: &mut State, tx: &mut Tx| s.fold(tx));
    let close = round(s, look, "fold", "Close", &icons::CLOSE, false)
        .pin(Some(room.side), Some(room.top + 6.0), None, None)
        .live_opacity(grow.late.smooth_with(slow))
        .live_rotation(grow.turn.smooth_with(MOVE))
        .on_press(|s: &mut State, tx: &mut Tx| s.fold(tx));
    let turn = |key, label, angle, corners, to: Option<usize>| {
        let button = turner(s, look, key, label, angle, corners, to.is_some());
        match to {
            Some(i) => button.on_press(move |s: &mut State, tx: &mut Tx| {
                s.turned = i;
                s.glide.days.tall.set(tall(span.weeks(i, week) as f32));
                tx.scroll_to(MONTHS, wide * i as f32, 0.0);
                tx.haptic(Haptic::Selection);
            }),
            None => button,
        }
    };
    let turns = row()
        .absolute(room.side - 8.0 + wide - 10.0 - 90.0, room.top + 6.0)
        .gap(2.0)
        .live_opacity(grow.late.smooth_with(slow))
        .child(turn("month before", "Month before", FRAC_PI_2, [22.0, 8.0, 8.0, 22.0], now.checked_sub(1)))
        .child(turn("month after", "Next month", -FRAC_PI_2, [8.0, 22.0, 22.0, 8.0], Some(now + 1).filter(|&i| i < span.count)));
    let shade = layer().key("fold shade").hit().role("button").label("Close").on_press(|s: &mut State, tx: &mut Tx| s.fold(tx));
    let all = layer().key("calendar").child(shade).child(panel).child(title).child(close).child(turns);
    Some(if open { all } else { all.inert().a11y_hidden() })
}

/// The name of a month, with its year when that is another one.
pub fn name(look: &Look, month: NaiveDate, today: NaiveDate) -> El {
    let year = (month.year() != today.year()).then(|| text(month.year().to_string()).font(look::HEAD_SOFT).color(look.soft).nowrap());
    row().items_center().gap(8.0).h(36.0).origin(0.0, 0.5).child(text(month.format("%B").to_string()).font(look::HEAD).color(look.ink).nowrap()).children(year)
}

/// Half of the button that turns to another month.
fn turner(s: &State, look: &Look, key: &'static str, label: &str, angle: f32, corners: [f32; 4], able: bool) -> El {
    let on = s.touch.on(key);
    let arrow: &'static Icon = &icons::KEYBOARD_ARROW_DOWN;
    el().touched(key)
        .role("button")
        .label(label)
        .disabled(!able)
        .size(44.0, 44.0)
        .center()
        .corners(if on { [16.0; 4] } else { corners })
        .fill(if on { look.high } else { look.card })
        .motion(MOVE_FAST)
        .child(icon(arrow, 24.0).color(if able { look.ink } else { look.ink.alpha(0.38) }).rotate(angle))
}

fn month(s: &State, look: &Look, first: NaiveDate, week: u32, here: NaiveDate, has: &HashSet<NaiveDate>) -> El {
    let seventh = || el().grow(1.0).flex_basis(0.0).center();
    let letter = |i: u32| seventh().child(text(["M", "T", "W", "T", "F", "S", "S"][((i + week) % 7) as usize]).font(look::LABEL).color(look.soft));
    let mut all = col().w_full().px(16.0).gap(4.0).child(row().w_full().py(8.0).a11y_hidden().children((0..7).map(letter)));
    let mut day = first - Days::new(ahead(first, week) as u64);
    while day.month() == first.month() || day < first {
        let mut line = row().w_full();
        for _ in 0..7 {
            line = line.child(seventh().h(44.0).children((day.month() == first.month()).then(|| one(s, look, day, day == here, has.contains(&day)))));
            day = day + Days::new(1);
        }
        all = all.child(line);
    }
    all
}

fn one(s: &State, look: &Look, day: NaiveDate, here: bool, has: bool) -> El {
    let key = format!("on {day}");
    let on = s.touch.on(&key);
    let ink = if here { look.on_primary } else { look.ink };
    let cell = el()
        .size(44.0, 44.0)
        .center()
        .radius(if on { 14.0 } else { 22.0 })
        .fill(match (here, on) {
            (true, true) => look.deep,
            (true, false) => look.primary,
            (false, true) => look.high,
            (false, false) => look.high.alpha(0.0),
        })
        .motion(MOVE_FAST)
        .child(text(day.day().to_string()).font(look::LABEL_LARGE).color(if has || here { ink } else { ink.alpha(0.38) }));
    if has {
        cell.touched(key).role("button").label(day.title()).a11y_selected(here).on_press(move |s: &mut State, tx: &mut Tx| s.jump(day, tx))
    } else {
        cell
    }
}

impl State {
    /// Opens the calendar at the month the list shows.
    pub fn unfold(&mut self, tx: &mut Tx) {
        let Some(record) = &self.record else { return };
        let today = day_of(self.now);
        self.turned = Span::of(record, today).at(self.month.unwrap_or(today));
        let head = &self.glide.heads[TIMELINE];
        self.glide.days.fold(head.place.get(), head.size.get(), true);
        self.days = Shelf::Open;
        tx.haptic(Haptic::Impact(ImpactStrength::Light));
    }

    pub fn fold(&mut self, tx: &mut Tx) {
        let head = &self.glide.heads[TIMELINE];
        self.fold_to(head.place.get(), head.size.get(), tx);
    }

    fn fold_to(&mut self, name: [f32; 2], size: f32, tx: &mut Tx) {
        self.glide.days.fold(name, size, false);
        self.days = Shelf::Leaving(Instant::now() + FOLD);
        tx.wake_after(FOLD);
    }

    /// Goes to a day in the list, at once.
    pub fn jump(&mut self, day: NaiveDate, tx: &mut Tx) {
        let newest = self.record.as_ref().and_then(|record| record.days.first()).is_none_or(|first| first.day == day);
        if newest {
            tx.scroll_to_instant(LISTS[TIMELINE], 0.0, 0.0);
            self.fold_to([0.0, 0.0], 1.0, tx);
        } else {
            tx.scroll_key_to(format!("day {day}"), 4.0);
            self.fold_to([56.0, -53.0], SMALL, tx);
        }
        tx.haptic(Haptic::Selection);
    }

    /// True once it has folded together.
    pub fn folded(&mut self) -> bool {
        let over = matches!(self.days, Shelf::Leaving(until) if until <= Instant::now());
        if over {
            self.days = Shelf::Away;
        }
        over
    }
}
