//! The bar at the foot: three tabs on a pane of glass, and a round button for the search beside it.

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_4, PI};

use rune::{Color, El, LiveShape, Shape, Tx, el, icon, row, text};

use crate::feel::{Feel, MOVE, MOVE_FAST, Press, pane, swap};
use crate::frame::Room;
use crate::icons;
use crate::look::{self, Look};
use crate::record::Record;
use crate::state::{HOME, State, TIMELINE};
use crate::tasks;

pub const HEIGHT: f32 = 60.0;
const RIM: f32 = 6.0;
const TAB: f32 = HEIGHT - 2.0 * RIM;

struct Tab {
    key: &'static str,
    name: &'static str,
    /// What the tab says when its page is scrolled: there is a way back to its top.
    top: &'static str,
    line: &'static rune::Icon,
    full: &'static rune::Icon,
}

const TABS: [Tab; 3] = [
    Tab { key: "tab-home", name: "Home", top: "Top", line: &icons::HOME, full: &icons::HOME_FILLED },
    Tab { key: "tab-timeline", name: "Timeline", top: "Today", line: &icons::VIEW_AGENDA, full: &icons::VIEW_AGENDA_FILLED },
    Tab { key: "tab-projects", name: "Projects", top: "Top", line: &icons::STACKS, full: &icons::STACKS_FILLED },
];

pub fn dock(s: &State, look: &'static Look, room: Room, record: &Record) -> El {
    row()
        .key("dock")
        .pin(Some(0.0), None, Some(0.0), Some(room.below + 4.0))
        .justify_center()
        .gap(12.0)
        .child(bar(s, look, record))
        .child(search(s, look))
}

/// The pane of glass. Over a conversation it says how far its tasks got, everywhere else it holds the tabs.
fn bar(s: &State, look: &'static Look, record: &Record) -> El {
    let face = match tasks::face(s, look, record) {
        Some(face) => swap("tasks", 1.0, face),
        None => swap("tabs", -1.0, tabs(s, look)),
    };
    let face = row().key("face").h(HEIGHT).clip_x().motion(MOVE).child(face);
    row().key("tabs").h(HEIGHT).motion(MOVE).afloat(look).radius(HEIGHT / 2.0).child(pane(look, HEIGHT / 2.0)).child(face)
}

fn tabs(s: &State, look: &Look) -> El {
    let slots = TABS.iter().enumerate().map(|(i, tab)| slot(s, look, i, tab));
    row().role("tablist").h(HEIGHT).px(RIM).items_center().children(pill(s, look)).children(slots)
}

fn slot(s: &State, look: &Look, i: usize, tab: &'static Tab) -> El {
    let here = s.tab == i && s.pile.is_empty();
    let top = here && s.away[i];
    let glide = &s.glide.tabs[i];
    let picture = el()
        .size(22.0, 22.0)
        .child(icon(tab.line, 22.0).color(look.ink).absolute(0.0, 0.0).live_opacity(&glide.line))
        .child(icon(tab.full, 22.0).color(look.on_pale).absolute(0.0, 0.0).live_opacity(&glide.full));
    let words = |words: &'static str| text(words).font(look::LABEL_LARGE).color(look.on_pale).nowrap().pr(3.0);
    let face = if top {
        let picture = icon(&icons::ARROW_UPWARD, 22.0).color(look.on_pale);
        swap("top", 1.0, row().items_center().gap(7.0).child(picture).child(words(tab.top)))
    } else {
        let mut face = row().items_center().gap(7.0).child(picture);
        if s.tab == i && s.named() {
            face = face.child(words(tab.name).key("name"));
        }
        swap("name", -1.0, face)
    };
    row()
        .touched(tab.key)
        .role("tab")
        .label(tab.name)
        .checked(s.tab == i)
        .description(if here { tab.top } else { "" })
        .h(TAB)
        .px(16.0)
        .center()
        .clip_x()
        .motion(MOVE)
        .on_press(move |s: &mut State, tx: &mut Tx| s.go(i, tx))
        .child(el().scale(if s.touch.on(tab.key) { 0.9 } else { 1.0 }).scale_motion(MOVE_FAST).live_scale(&glide.size).child(face))
}

/// The mark under the tab in front. It stretches from one tab to the next with the finger, and is a little lighter
/// at the top than at the bottom.
pub struct Mark {
    shape: LiveShape,
    tabs: Cell<[[f32; 4]; 3]>,
    colors: Cell<[Color; 2]>,
}

impl Default for Mark {
    fn default() -> Self {
        Self { shape: LiveShape::new(Shape::default()), tabs: Default::default(), colors: Cell::new([Color::TRANSPARENT; 2]) }
    }
}

impl Mark {
    /// Puts it between the tabs: 0 is under the first one, 1.5 half way between the second and the third.
    pub fn lay(&self, at: f32) {
        let (tabs, [upper, lower], at) = (self.tabs.get(), self.colors.get(), at.clamp(0.0, 2.0));
        let from = (at.floor() as usize).min(1);
        let part = at - from as f32;
        let ([left, top, width, height], [next, _, wide, _]) = (tabs[from], tabs[from + 1]);
        // Nothing has been laid out yet.
        if height == 0.0 {
            return;
        }
        let start = left + (next - left) * part.powf(1.6);
        let end = (left + width) + (next + wide - left - width) * (1.0 - (1.0 - part).powf(1.6));
        self.shape.update(|shape| graded(shape, [start, top, end - start, height], upper, lower));
    }
}

/// The mark, and below it an empty element that notices when the tabs change their widths.
fn pill(s: &State, look: &Look) -> [El; 2] {
    let over = || el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let (at, mark) = (s.glide.at.clone(), s.glide.mark.clone());
    mark.colors.set([look.pill, look.pill_low]);
    let shown = over().live_shape(&mark.shape);
    let tabs = over().shape_between(TABS.map(|tab| tab.key.into()), move |tabs, shape| {
        if let Some(tabs) = tabs {
            mark.tabs.set(tabs);
            mark.lay(at.get());
        }
        shape
    });
    [tabs, shown]
}

/// A pill whose color changes from the top to the bottom. The flat one below it makes its edge smooth.
fn graded(shape: Shape, [left, top, width, height]: [f32; 4], upper: Color, lower: Color) -> Shape {
    const STEPS: usize = 40;
    let (round, middle) = (height / 2.0, top + height / 2.0);
    let edge = |i: usize| {
        let turn = PI * i as f32 / STEPS as f32;
        let (inset, y) = ((round - 0.4) * turn.sin(), middle - (round - 0.4) * turn.cos());
        ([left + round - inset, y], [left + width - round + inset, y])
    };
    let (mut points, mut colors) = (Vec::with_capacity(6 * STEPS), Vec::with_capacity(2 * STEPS));
    for i in 0..STEPS {
        let ((a, b), (c, d)) = (edge(i), edge(i + 1));
        points.extend([a, b, c, b, d, c]);
        // Every triangle has one color.
        colors.extend([upper.mix(lower, ((a[1] + c[1]) / 2.0 - top) / height); 2]);
    }
    shape.rounded_rect([left, top, width, height], round, upper.mix(lower, 0.5)).triangles(points, colors)
}

fn search(s: &State, look: &Look) -> El {
    let on = s.touch.on("search");
    el().touched("search")
        .role("button")
        .label("Search")
        .size(HEIGHT, HEIGHT)
        .center()
        .radius(if on { 20.0 } else { HEIGHT / 2.0 })
        .linear_gradient(FRAC_PI_4 * 3.0, vec![(0.0, look.find), (0.5, look.find_mid), (1.0, look.find_low)])
        .border(1.0, look.rim)
        .motion(MOVE_FAST)
        .shadow(6.0, 18.0, look.glow)
        .on_press(|s: &mut State, _: &mut Tx| s.look_for(true))
        .child(icon(&icons::SEARCH, 24.0).color(look.on_find))
}
