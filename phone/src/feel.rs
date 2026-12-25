//! How things move and how they answer to a finger.

use std::f32::consts::FRAC_PI_2;
use rune::time::Instant;
use std::time::Duration;

use rune::{GrowthSpec, ScrollFling, ScrollPos, ScrollSource, Anim, AnimExt, Color, Curve, Easing, El, Icon, LoopSpec, Shadow, Spring, Transition, Tx, col, el, icon, row, text};

use crate::base::base;
use crate::glass::{GLASS, REACH};
use crate::look::{self, Kind, Look, Tint};
use crate::shapes::{self, Reach, SHAPES};
use crate::state::State;

/// Fades and colours: quick to start, slow to settle.
pub fn swift(seconds: f32) -> Anim {
    Anim::new(Curve::tween(seconds, Easing::cubic(0.22, 1.0, 0.36, 1.0)))
}

/// Rows that open and shut in place, with everything below them moving along.
pub fn folds() -> GrowthSpec {
    GrowthSpec { spring: MOVE, ..GrowthSpec::default() }
}

/// Material's springs for what moves.
pub const MOVE: Spring = Spring::from_omega_zeta(19.494, 0.8);
pub const MOVE_FAST: Spring = Spring::from_omega_zeta(28.284, 0.6);
pub const MOVE_SLOW: Spring = Spring::from_omega_zeta(14.142, 0.8);
/// And for what only fades or changes its colour.
pub const FADE: Spring = Spring::from_omega_zeta(40.0, 1.0);
pub const FADE_FAST: Spring = Spring::from_omega_zeta(61.644, 1.0);
/// A page or a row that comes to rest without swinging.
pub const REST: Spring = Spring::from_omega_zeta(19.494, 1.0);

pub trait Feel {
    /// One picture for as long as nothing in it changes, so that it can be moved without being drawn anew.
    fn kept(self, yes: bool) -> Self;
    /// The quiet tint over the whole shape while a finger is on it. It is always seen in full, also after a quick
    /// tap, and the higher the shape, the lighter it is.
    fn ink(self, color: Color, height: f32) -> Self;
    /// A card that lies on the page.
    fn card(self, look: &Look, radius: f32) -> Self;
    /// The shadows of something that floats over the page.
    fn afloat(self, look: &Look) -> Self;
}

impl Feel for El {
    fn kept(self, yes: bool) -> Self {
        if yes { self.cache() } else { self }
    }

    fn ink(self, color: Color, height: f32) -> Self {
        let ink = self.press(color.alpha(0.1 * (64.0 / height).sqrt().min(1.0))).press_motion(swift(0.08), swift(0.25));
        // A mouse shows what it could press. A finger hides it.
        if cfg!(target_os = "android") { ink } else { ink.hover(color.alpha(0.05)) }
    }

    fn card(self, look: &Look, radius: f32) -> Self {
        self.radius(radius).fill(look.card).border(1.0, look.hairline).box_shadows_slice(&lying(look))
    }

    fn afloat(self, look: &Look) -> Self {
        self.box_shadows_slice(&[Shadow { x: 0.0, y: 6.0, blur: 18.0, spread: 0.0, color: look.lift, inset: false }])
            .shadow_outside()
    }
}

fn lying(look: &Look) -> [Shadow; 2] {
    [
        Shadow { x: 0.0, y: 12.0, blur: 26.0, spread: -4.0, color: look.lift, inset: false },
        Shadow { x: 0.0, y: 2.0, blur: 5.0, spread: 0.0, color: look.near, inset: false },
    ]
}

/// The glass of a floating part. It lies under its content and takes its size.
pub fn pane(look: &Look, radius: f32) -> El {
    let pane = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius);
    // Without a graphics card, and after a start that failed, there are no special effects.
    if base().start.plain {
        return pane.fill(look.panel).border(1.0, look.line);
    }
    pane
        .effect(GLASS)
        .effect_data([look.dark as u8 as f32, 18.0, 14.0, 0.58])
        .effect_backdrop(true)
        .effect_backdrop_bounded(true)
        .effect_backdrop_coalesce(true)
        .effect_bleed(REACH)
        .effect_applies_opacity(true)
}

/// A project's shape with something on it, such as its icon.
pub fn on_shape(shape: &'static Reach, color: Color, size: f32, child: El) -> El {
    let drawn = rune::Shape::new().fill(shapes::drawn(shape, shape, 0.0, size, size, 0.0), color);
    el().size(size, size).center().shape(drawn).child(child)
}

/// What a finger is on. It stays so for a moment, so that a quick tap is seen as well.
#[derive(Default)]
pub struct Touch {
    key: Option<String>,
    since: Option<Instant>,
    until: Option<Instant>,
}

const SEEN: Duration = Duration::from_millis(100);

impl Touch {
    pub fn on(&self, key: &str) -> bool {
        self.key.as_deref() == Some(key)
    }

    fn change(&mut self, key: &str, down: bool, tx: &mut Tx) {
        let now = Instant::now();
        if down {
            *self = Self { key: Some(key.into()), since: Some(now), until: None };
        } else if self.on(key) {
            let left = SEEN.saturating_sub(self.since.map_or(SEEN, |since| now - since));
            self.until = Some(now + left);
            tx.wake_after(left);
        }
    }

    /// True when something was let go.
    pub fn settle(&mut self) -> bool {
        let over = self.until.is_some_and(|until| until <= Instant::now());
        if over {
            *self = Self::default();
        }
        over
    }
}

pub trait Press {
    /// Remembers in [`State::touch`] while a finger is on it.
    fn touched(self, key: impl Into<String>) -> Self;
}

impl Press for El {
    fn touched(self, key: impl Into<String>) -> Self {
        let key = key.into();
        self.key(key.clone()).hit().on_pressing_change(move |s: &mut State, down, tx: &mut Tx| s.touch.change(&key, down, tx))
    }
}

/// A round button. While a finger is on it, or while what it opened is there, it is squarer and darker.
pub fn round(s: &State, look: &Look, key: &'static str, label: &str, picture: &'static Icon, on: bool) -> El {
    let on = on || s.touch.on(key);
    el().touched(key)
        .role("button")
        .label(label)
        .size(44.0, 44.0)
        .center()
        .radius(if on { 14.0 } else { 22.0 })
        .fill(if on { look.dent } else { look.card })
        .border(1.0, look.rim)
        .motion(MOVE_FAST)
        .child(swap(label, 0.0, icon(picture, 22.0).color(look.ink)))
}

/// The main button of a page.
pub fn main(s: &State, look: &Look, key: &'static str, words: &str, picture: Option<&'static Icon>, able: bool) -> El {
    let on = s.touch.on(key);
    let color = if able { look.on_primary } else { look.ink.alpha(0.38) };
    let mut button = row()
        .touched(key)
        .role("button")
        .label(words)
        .disabled(!able)
        .h(56.0)
        .px(28.0)
        .gap(10.0)
        .center()
        .radius(if on { 16.0 } else { 28.0 })
        .fill(if !able { look.ink.alpha(0.1) } else if on { look.deep } else { look.primary })
        .motion(MOVE_FAST);
    if let Some(picture) = picture {
        button = button.child(icon(picture, 22.0).color(color));
    }
    button.child(text(words).font(look::TITLE).color(color))
}

/// Parts of a line, with a dot between those that say something.
pub fn about<const N: usize>(parts: [&str; N]) -> String {
    parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

/// A line that says more about the one above it.
pub fn quiet(words: impl Into<String>, look: &Look) -> El {
    text(words.into()).font(look::BODY).color(look.soft)
}

/// The name of a group.
pub fn label(words: impl Into<String>, look: &Look) -> El {
    text(words.into()).role("heading").font(look::BODY).color(look.soft)
}

/// One thing takes the place of another: `way` is 1 when the new one comes from below, -1 from above.
pub fn swap(key: impl Into<String>, way: f32, child: El) -> El {
    let slide = |y| Transition::opacity().combined(Transition::offset(0.0, y));
    let travel = Spring::from_omega_zeta(22.36, 0.8);
    el().child_exit(slide(-12.0 * way))
        .child_exit_motion(travel)
        .child_exit_opacity_motion(Anim::new(Curve::linear(0.08)))
        .child(
            child
                .key(key.into())
                .transition(slide(12.0 * way))
                .transition_motion(travel, travel)
                .transition_opacity_motion(Anim::new(Curve::linear(0.18)).delay(0.07), Anim::new(Curve::linear(0.08))),
        )
}

/// A small square in a project's colour with something on it.
pub fn badge(tint: Tint, child: El) -> El {
    el().size(42.0, 42.0).center().radius(14.0).fill(tint.back).child(child)
}

/// A project's icon. Where there is room for more, it stands on the project's shape, which turns while work goes on.
pub fn mark(kind: &Kind, shape: &'static Reach, open: bool, going: bool) -> El {
    let ground = on_shape(shape, kind.tint.back, 42.0, el());
    let ground = if going && open { ground.looping(LoopSpec::rotation(24.0)) } else { ground };
    let ground = el()
        .absolute(0.0, 0.0)
        .opacity(if open { 1.0 } else { 0.0 })
        .scale(if open { 1.0 } else { 0.6 })
        .scale_motion(MOVE)
        .child(ground);
    el().size(42.0, 42.0).center().child(ground).child(icon(kind.icon, 24.0).color(if open { kind.tint.on } else { kind.ink }))
}

/// The corners of a row in a group: the outer ones are round, the inner ones nearly square.
pub fn part(i: usize, count: usize, round: f32) -> [f32; 4] {
    let top = if i == 0 { round } else { 4.0 };
    let bottom = if i + 1 == count { round } else { 4.0 };
    [top, top, bottom, bottom]
}

/// A row in a group. Under a finger it comes loose from its neighbours.
pub fn bar(s: &State, look: &Look, key: impl Into<String>, (i, count): (usize, usize)) -> El {
    let key = key.into();
    let on = s.touch.on(&key);
    row()
        .touched(key)
        .role("button")
        .w_full()
        .items_center()
        .gap(14.0)
        .pt(13.0)
        .pb(13.0)
        .pl(14.0)
        .pr(16.0)
        .corners(if on { [20.0; 4] } else { part(i, count, 24.0) })
        .fill(if on { look.dent } else { look.fill })
        .motion(MOVE_FAST)
}

/// Two lines that belong together: what it is, and what there is to say about it.
pub fn pair(title: El, below: Option<El>) -> El {
    let lines = col().grow(1.0).min_w(0.0).gap(2.0).child(title);
    match below {
        Some(below) => lines.child(below),
        None => lines,
    }
}

/// Something that can't be undone: it only happens when the finger stays on it.
pub fn hold(s: &State, look: &Look, key: &'static str, (words, holding): (&str, &str), picture: &'static Icon) -> El {
    let on = s.touch.on(key);
    let color = if on { look.on_error } else { look.error };
    let filled = el()
        .absolute(0.0, 0.0)
        .h_full()
        .w_frac(if on { 1.0 } else { 0.0 })
        .fill(look.on_error.alpha(0.22))
        .frame_motion(Anim::new(Curve::linear(if on { HOLD } else { 0.25 })));
    row()
        .key(key)
        .role("button")
        .label(words)
        .w_full()
        .min_h(44.0)
        .gap(8.0)
        .center()
        .radius(22.0)
        .clip_rounded(22.0)
        .fill(if on { look.error } else { look.error_container })
        .motion(FADE)
        .hit()
        .child(filled)
        .child(icon(picture, 18.0).color(color))
        .child(text(if on { holding } else { words }).font(look::LABEL_LARGE).color(color))
}

pub const HOLD: f32 = 1.3;

pub trait Held {
    /// Runs when a finger stayed on a [`hold`] until it was full.
    fn on_held(self, key: &'static str, act: impl Fn(&mut State, &mut Tx) + 'static) -> Self;
}

impl Held for El {
    fn on_held(self, key: &'static str, act: impl Fn(&mut State, &mut Tx) + 'static) -> Self {
        let act = std::rc::Rc::new(act);
        self.on_pressing_change(move |s: &mut State, down, tx: &mut Tx| {
            s.touch.change(key, down, tx);
            s.holding = down.then(|| (Instant::now() + Duration::from_secs_f32(HOLD), act.clone() as _));
            if down {
                tx.wake_after(Duration::from_secs_f32(HOLD));
            }
        })
    }
}

pub type Act = Box<dyn Fn(&mut State, &mut Tx)>;

/// Buttons that belong together. The one under the finger takes some room from its neighbour.
pub fn twins(s: &State, look: &Look, acts: Vec<(&'static str, &'static str, &'static Icon, Act)>) -> El {
    let count = acts.len();
    let held = acts.iter().position(|(key, ..)| s.touch.on(key));
    let mut all = row().gap(3.0);
    for (i, (key, label, picture, act)) in acts.into_iter().enumerate() {
        let on = held == Some(i);
        let left = if i == 0 && !on { 22.0 } else { 12.0 };
        let right = if i + 1 == count && !on { 22.0 } else { 12.0 };
        let width = if on && count > 1 {
            54.0
        } else if held.is_some_and(|other| other.abs_diff(i) == 1) {
            42.0
        } else {
            48.0
        };
        let face = icon(picture, 24.0).color(look.ink);
        all = all.child(
            el().touched(key)
                .role("button")
                .label(label)
                .size(width, 44.0)
                .center()
                .corners([left, right, right, left])
                .fill(look.card)
                .motion(MOVE_FAST)
                .press(look.ink.alpha(0.06))
                .child(face)
                .on_press(act),
        );
    }
    all
}

/// Something is on its way: the shapes of the projects turn into one another.
pub fn loader(s: &State, look: &Look, size: f32) -> El {
    s.loading.set(true);
    let color = look.primary;
    let step = s.step as f32;
    el().size(size, size).looping(LoopSpec::rotation(4.666)).shape_between_morph(
        [],
        (step, step),
        Spring::from_omega_zeta(200f32.sqrt(), 0.6),
        |from: &(f32, f32), to, part| (to.0, from.1 + (to.1 - from.1) * part),
        move |_, at, shape| {
            let (goal, at) = at.copied().unwrap_or((1.0, 1.0));
            let from = (goal - 1.0).max(0.0);
            let shapes = |i: f32| &SHAPES[i as usize % SHAPES.len()];
            shape.fill(shapes::drawn(shapes(from), shapes(goal), at - from, size * 38.0 / 48.0, size, at * FRAC_PI_2), color)
        },
    )
}

/// How a list runs on after a quick swipe. Rune lets it glide for three seconds and more, everywhere else on Android it
/// has come to rest after about half of that. So the glide is taken over at its start and braked twice: firmly, then
/// gently. It ends just where and when one of Android's own lists would.
#[derive(Default)]
pub struct Brake {
    /// Where the glide began, and when.
    start: Option<(f64, Instant)>,
    /// How fast it was at that place, how firmly it is being braked, and the speed at which the gentle part begins.
    firm: Option<(f32, f32, f32)>,
    done: bool,
}

/// How long one of Android's lists glides that starts this fast, in points per second.
fn lasts(speed: f32) -> f32 {
    (speed / 2224.0).powf(0.7364)
}

impl Brake {
    pub fn on(&mut self, key: &str, at: &ScrollPos, tx: &mut Tx) {
        if !cfg!(target_os = "android") {
            return;
        }
        if at.source != ScrollSource::Momentum {
            return *self = Self::default();
        }
        let (now, off) = (Instant::now(), f64::from(at.offset[1]));
        let Some((from, since)) = self.start else {
            self.start = Some((off, now));
            return;
        };
        let went = (off - from) as f32;
        let mut brake = |speed: f32, by: f32| tx.fling_with(key, [0.0, -speed * went.signum()], ScrollFling::deceleration(by));
        match self.firm {
            _ if self.done => {}
            None => {
                // A few pictures tell the speed well enough. Until then Rune slows it down, by twice its speed a second.
                let time = now.duration_since(since).as_secs_f32();
                if time < 0.022 || went == 0.0 {
                    return;
                }
                let speed = went.abs() * 2.002 / (1.0 - (-2.002 * time).exp()) - 2.002 * went.abs();
                if speed < 120.0 {
                    self.done = true;
                    return;
                }
                let by = 1.75 * speed / lasts(speed);
                self.start = Some((off, now));
                self.firm = Some((speed, by, 0.3 * speed));
                brake(speed, by);
            }
            Some((speed, by, gentle)) => {
                let left = (speed * speed - 2.0 * by * went.abs()).max(0.0).sqrt();
                if left <= gentle.max(0.0) + by * 0.004 {
                    self.done = true;
                    let left = left.clamp(0.7 * gentle, 1.1 * gentle);
                    brake(left, 0.5 * speed / lasts(speed) * left / gentle);
                }
            }
        }
    }
}
