//! The frame of the app: three pages side by side, the pages that lie over them, their headings, and the bar at the foot.

use std::f32::consts::PI;
use std::sync::Arc;

use rune::{Anim, AnimExt, BackGestureEvent, Cx, Drag, El, ScrollPos, ScrollSnapAlign, ScrollSnapAxis, ScrollSnapStop, ScrollSnapType, ScrollSource, ScrollSpec, SwipeEdge, Transition, Tx, col, el, icon, row, text, text::measure};

use crate::computers::computers;
use crate::days::{days, name};
use crate::dock::{self, dock};
use crate::feel::{Feel, Press, MOVE, MOVE_FAST, REST, round, swift};
use crate::home::{home, invite};
use crate::icons;
use crate::look::{self, Dated, Look, look, duration};
use crate::meet;
use crate::projects::{since, history, one, projects, tools, trail};
use crate::record::{Record, day_of};
use crate::search::{menu, search, seek, tune};
use crate::sheets;
use crate::side::{Shelf, behind, side};
use crate::state::{Cut, HOME, Head, LISTS, Leaf, PAGER, PROJECTS, Page, RISE, SMALL, Sheet, State, TIMELINE, WAY};
use crate::timeline::timeline;

/// The place there is: the window, the system's bars, and the margin of a page.
#[derive(Clone, Copy)]
pub struct Room {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub below: f32,
    pub side: f32,
    /// A sheet or the sidebar moves the pages as a whole. Until it has gone their lists are pictures.
    pub held: bool,
}

impl Room {
    fn of(cx: &Cx<State>, zoom: f32) -> Self {
        let (width, height) = cx.window_size();
        let [top, _, below, _] = cx.safe_area().map(|edge| edge / zoom);
        let bar = cx.chrome_insets();
        // A window without a status bar still gets some air above its buttons.
        Self { width, height, top: top.max(bar.height).max(bar.top).max(10.0), below, side: ((width - 640.0) / 2.0).max(16.0), held: false }
    }

    /// What a list leaves free at its end, so that nothing stays under the bar.
    pub fn foot(&self) -> f32 {
        self.below + dock::HEIGHT + 28.0
    }
}

/// Where a page's sheet begins under the status bar once it has risen.
const SHEET: f32 = 60.0;
pub const ROUND: f32 = 27.0;
/// The corners of a page that is on its way.
pub const LOOSE: f32 = 31.0;
/// The least width a page needs.
const NARROW: f32 = 280.0;
/// The line of a heading.
const LINE: f32 = 36.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // A phone tells its own way of writing the time when the app starts, a browser its page's.
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    crate::look::count_to_24(cx.uses_24_hour_time());
    // Larger letters come with everything around them, up to where a page would get too narrow for its words.
    // The width comes at the size asked for before, as soon as that has taken effect.
    let (seen, whole, zoom) = s.zoom.get();
    let width = cx.window_size().0;
    let whole = if width == seen { whole } else if zoom > 0.0 { width * zoom } else { width };
    let zoom = cx.system_text_scale().clamp(0.85, 2.0).min((whole / NARROW).max(1.0));
    s.zoom.set((width, whole, zoom));
    cx.zoom(zoom);
    let keyboard = cx.keyboard_inset() / zoom;
    let look = look(cx.system_dark());
    let room = Room::of(cx, zoom);
    s.width.set(room.width);
    let ground = el().w_full().h_full().fill(look.ground);
    let Some(record) = &s.record else { return ground };
    // Before the first computer there is only the way to get to know one.
    let empty = record.hosts.is_empty();
    let sheet = sheets::sheet(s, look, room, keyboard, record);
    let apart = sheet.is_some() || s.side != Shelf::Away;
    let room = Room { held: apart, ..room };
    let mut pages = layer().key("pages").live_scale(s.glide.back.smooth_with(s.side.way()));
    if empty {
        pages = pages.child(invite(s, look, room));
    } else {
        let tabs = still(tabs(s, look, room, keyboard, record), s.days.here());
        let mut all = layer().key("all").child(beneath(s, layer().key("tabs"), 0).child(tabs).children((!s.pile.is_empty()).then(|| shade(look, "shade".into()))));
        for (i, leaf) in s.pile.iter().enumerate() {
            all = all.children(leafed(s, look, room, record, i, leaf).into_iter().flatten());
        }
        pages = pages.child(all).child(still(foot(s, look, room, record), s.days.here())).children(days(s, look, room, record));
    }
    if apart {
        // The pages step back.
        pages = pages.fill(look.ground).clip_corners([0.0; 4]).children(corners(s, look));
    }
    if sheet.is_some() || s.side.here() {
        // Nothing on them can be reached.
        pages = pages.inert().a11y_hidden();
    }
    let home = !empty && s.tab == HOME && s.pile.is_empty() && s.search.is_none() && sheet.is_none() && s.side != Shelf::Open;
    let low = sheet.is_some() && sheets::low(room, keyboard);
    let pages = cut(pages, "cut sheet", &s.glide.over, 0.0, None, low);
    let pages = cut(pages, "cut side", &s.glide.shelf, LOOSE, Some(s.side.way()), apart);
    let ground = ground.children(apart.then(|| behind(s, look))).child(pages).children(side(s, look, room, keyboard, record)).children(sheet).children(s.flight.as_ref().map(|flight| flight.show(look, room)));
    let ground = if home { ground.on_edge_drag(SwipeEdge::Left, room.width, |s: &mut State, drag: &mut Drag, tx: &mut Tx| s.pull(drag, tx)) } else { ground };
    // Android asks only while something here answers. Otherwise Back leaves the app.
    // The strip a window is held by, where the pages reach up to its edge.
    let bar = cx.chrome_insets().height;
    let ground = ground.children((bar > 0.0).then(|| el().key("window").pin(Some(0.0), Some(0.0), Some(0.0), None).h(bar).window_drag()));
    let ground = ground.on_paste(meet::pasted);
    if s.closes() { ground.on_back_gesture(back) } else { ground }
}

/// The round corners of the pages while they are smaller. Like a list's [`rim`] they lie over them, in the color of what is around the pages.
fn corners(s: &State, look: &Look) -> [El; 4] {
    [("a", false, false), ("b", true, false), ("c", false, true), ("d", true, true)].map(|(key, right, low)| {
        let ring = |color| {
            let at = |far: bool| if far { -2.0 * LOOSE } else { -LOOSE };
            el().absolute(at(right), at(low)).size(4.0 * LOOSE, 4.0 * LOOSE).radius(2.0 * LOOSE).border(LOOSE, color)
        };
        let edge = |here: bool| here.then_some(0.0);
        el().key(key)
            .pin(edge(!right), edge(!low), edge(right), edge(low))
            .size(LOOSE, LOOSE)
            .clip_corners([0.0; 4])
            .inert()
            .a11y_hidden()
            .child(ring(look.ground))
            .child(ring(look.scrim).live_opacity(s.glide.side.smooth_with(s.side.way())))
    })
}

/// Back, for everything that isn't a page: those follow the finger themselves.
fn back(s: &mut State, event: BackGestureEvent, tx: &mut Tx) -> bool {
    let side = s.sheet.is_none() && s.seek.is_none() && s.side == Shelf::Open;
    match event {
        BackGestureEvent::Progressed { progress, .. } if side => s.lean(progress),
        BackGestureEvent::Cancelled if side => s.shelve(true, tx),
        BackGestureEvent::Committed => drop(s.back(tx)),
        _ => {}
    }
    true
}

/// What lies beneath page `i` isn't painted once that page has arrived. It is back at once when the page leaves, or when a finger pulls it.
fn beneath(s: &State, part: El, i: usize) -> El {
    let covered = s.pile.get(i).is_some_and(|leaf| !leaf.held);
    part.opacity(if covered { 0.0 } else { 1.0 }).opacity_motion(if covered { Anim::INSTANT.delay(0.6) } else { Anim::INSTANT })
}

/// `part`, cut where a panel lies over it, `far` points beyond the panel's edge as its corners are round.
fn cut(part: El, key: &'static str, cut: &Cut, far: f32, way: Option<Anim>, on: bool) -> El {
    let outer = el().key(key).pin(Some(-far), Some(0.0), Some(0.0), Some(0.0));
    let outer = if on { outer.clip_corners([0.0; 4]) } else { outer };
    let inner = el().key("in").pin(Some(far), Some(0.0), Some(0.0), Some(0.0)).child(part);
    match way {
        Some(way) => outer.live_offset(cut.there.smooth_with(way)).child(inner.live_offset(cut.back.smooth_with(way))),
        None => outer.live_offset(&cut.there).child(inner.live_offset(&cut.back)),
    }
}

/// Everything that covers a page darkens it.
fn shade(look: &Look, key: String) -> El {
    layer().key(key).fill(look.scrim).transition(Transition::opacity()).transition_motion(REST, REST)
}

/// Nothing on it can be reached while something lies over it.
fn still(page: El, covered: bool) -> El {
    if covered { page.inert().a11y_hidden() } else { page }
}

pub fn layer() -> El {
    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// A page under another one has moved a little to the side.
fn under(page: El, room: Room, covered: bool) -> El {
    let page = page.offset(if covered { -room.width / 4.0 } else { 0.0 }, 0.0).offset_motion(REST);
    if covered { page.a11y_hidden().inert() } else { page }
}

fn tabs(s: &State, look: &'static Look, room: Room, typing: f32, record: &Arc<Record>) -> El {
    let width = room.width;
    let trip = s.under_way();
    let mut pager = row()
        .key(PAGER)
        .w_full()
        .h_full()
        .scroll_x()
        .scroll_snap_type(ScrollSnapType::Mandatory(ScrollSnapAxis::X))
        .on_scroll_offset_state(move |s: &mut State, at: ScrollPos, tx: &mut Tx| s.moved(at.offset[0] / width, at.source == ScrollSource::Direct, tx));
    for page in [HOME, TIMELINE, PROJECTS] {
        let content = match page {
            HOME => home(s, look, room, record),
            TIMELINE => timeline(s, look, room, record),
            _ => projects(s, look, room, record),
        };
        let list = column(room, RISE, content).key(LISTS[page]).on_scroll_offset_state(move |s: &mut State, at: ScrollPos, tx: &mut Tx| s.scrolled(page, &at, tx));
        let mut leaf = el()
            .w(room.width)
            .h(room.height)
            .scroll_snap_align(ScrollSnapAlign::Start)
            .scroll_snap_stop(ScrollSnapStop::Always)
            .children(white(look, room, &s.glide.heads[page], 0.0))
            .child(list)
            .children(rim(look, room));
        if trip && page != PROJECTS {
            leaf = leaf.live_opacity(&s.glide.seen[page]);
        }
        if trip && page == HOME {
            leaf = leaf.live_offset(&s.glide.held);
        }
        pager = pager.child(leaf);
    }
    let seeking = s.search.is_some();
    let (words, picture) = if seeking { ("Back", &icons::ARROW_BACK) } else { ("Menu", &icons::MENU) };
    let way = round(s, look, "menu", words, picture, false);
    let page = layer()
        .key("tabs")
        .child(
            el().key(WAY)
                .absolute(0.0, 0.0)
                .size(1.0, 1.0)
                .scroll_x()
                .inert()
                .a11y_hidden()
                .child(el().size(1001.0, 1.0))
                .on_scroll_offset_state(|s: &mut State, at: ScrollPos, tx: &mut Tx| {
                    s.along(at.offset[0] / 1000.0);
                    tx.live_only();
                }),
        )
        .child(still(pager.absolute(0.0, 0.0), seeking))
        .child(still(heads(s, look, room, record), seeking))
        .child(still(seek(s, look, room), seeking))
        .children(search(s, look, room, typing, record))
        .child(tune(s, look, room))
        .child(way.pin(Some(room.side), Some(room.top + 6.0), None, None).on_press(|s: &mut State, tx: &mut Tx| if s.search.is_some() { s.look_for(false) } else { s.shelve(true, tx) }))
        .children(menu(s, look, room, record));
    under(page, room, !s.pile.is_empty())
}

/// The list of a page. It lies on a white sheet that first rises under the heading, `far` up. Then the list scrolls inside the sheet, whose upper corners are the [`rim`]'s.
pub fn column(room: Room, far: f32, content: El) -> El {
    let top = room.top + SHEET;
    col()
        .pin(Some(0.0), Some(top), Some(0.0), Some(0.0))
        .scroll(ScrollSpec::default())
        .clip_corners([0.0; 4])
        .kept(room.held)
        .child(el().h(far))
        .child(col().w_full().min_h(room.height - top).pb(room.foot()).child(content))
}

/// The upper corners of a list. They lie over it in the colour of the ground: cutting the list itself round would make everything in it much more work to draw.
pub fn rim(look: &Look, room: Room) -> [El; 2] {
    let corner = |key: &'static str, left, right, x: f32| {
        // A ring whose hole is as round as the sheet.
        let ring = el().absolute(x, -ROUND).size(4.0 * ROUND, 4.0 * ROUND).radius(2.0 * ROUND).border(ROUND, look.ground);
        el().key(key).pin(left, Some(room.top + SHEET), right, None).size(ROUND, ROUND).clip_corners([0.0; 4]).inert().a11y_hidden().child(ring)
    };
    [corner("left rim", Some(0.0), None, -ROUND), corner("right rim", None, Some(0.0), -2.0 * ROUND)]
}

/// The white sheet, `foot` round at its lower corners. It lies beneath the list and isn't a part of it.
pub fn flat(look: &Look, room: Room, foot: f32) -> El {
    el().pin(Some(0.0), Some(room.top + SHEET), Some(0.0), Some(0.0)).corners([ROUND, ROUND, foot, foot]).fill(look.panel)
}

/// The white sheet that rises with its list. A second piece stays at the lower edge, where the first one leaves room.
fn white(look: &Look, room: Room, head: &Head, foot: f32) -> [El; 2] {
    let far = RISE + head.tall.get();
    let piece = |corners| el().corners(corners).fill(look.panel);
    [
        piece([0.0, 0.0, foot, foot]).key("white foot").pin(Some(0.0), None, Some(0.0), Some(0.0)).h(far + foot + 2.0),
        piece([ROUND, ROUND, 0.0, 0.0]).key("white").pin(Some(0.0), Some(room.top + SHEET + far), Some(0.0), Some(foot)).live_offset(&head.sheet),
    ]
}

/// A page of the pile, without its white sheet. Its corners are round, to be seen while it is on its way.
/// Each part has its own round corners: cutting the whole page round would be much more work to draw.
pub fn paper(look: &Look, room: Room) -> El {
    layer().child(el().key("paper").pin(Some(0.0), Some(0.0), Some(0.0), None).h(room.height / 2.0).corners([LOOSE, LOOSE, 0.0, 0.0]).fill(look.ground))
}

/// The same white sheet with one thing in the middle of it.
pub fn blank(look: &Look, room: Room, content: El) -> El {
    flat(look, room, LOOSE).center().px(48.0).pb(room.foot()).child(content)
}

/// The three headings lie over the pages. Each moves with its own page: [`Head`].
fn heads(s: &State, look: &Look, room: Room, record: &Record) -> El {
    let today = day_of(s.now);
    let mut all = el().pin(Some(0.0), Some(room.top), Some(0.0), None).h(0.0);
    for page in [HOME, TIMELINE, PROJECTS] {
        let line = heading(&s.glide.heads[page], room, 0.0);
        let title = |title: String| text(title).font(look::HEAD).color(look.ink).nowrap();
        let more = |more: String| text(more).font(look::HEAD_SOFT).color(look.soft).nowrap();
        let line = match page {
            HOME => line.child(title(today.weekday())).child(more(today.brief())),
            // The calendar has taken it.
            TIMELINE if s.days != Shelf::Away => continue,
            TIMELINE => line
                .child(name(look, s.month.unwrap_or(today), today))
                .child(icon(&icons::KEYBOARD_ARROW_DOWN, 28.0).color(look.soft))
                .touched("month")
                .on_press(|s: &mut State, tx: &mut Tx| s.unfold(tx)),
            _ => line.child(title(String::from("Projects"))).child(more(duration(since(&record.pieces, s.past.from(today), s.sieves[PROJECTS].host.as_ref())))),
        };
        all = all.child(line);
    }
    all
}

/// The line of a heading. It lies large over its page and moves up beside the round button.
fn heading(head: &Head, room: Room, tall: f32) -> El {
    row()
        .role("heading")
        .items_center()
        .gap(8.0)
        .absolute(room.side, 63.0)
        .h(LINE + tall)
        .origin(0.0, 0.5)
        .live_offset(&head.place)
        .live_scale(&head.size)
        .live_opacity(&head.seen)
}

/// A page on the pile. It comes in from the right and leaves the same way, or with the finger that pulls it back.
fn leafed(s: &State, look: &'static Look, room: Room, record: &Arc<Record>, i: usize, leaf: &Leaf) -> Option<[El; 2]> {
    let page = match &leaf.page {
        Page::Chat(id) => crate::chat::reader(s, look, room, record, id)?,
        _ => plain(s, look, room, record, i, leaf)?,
    };
    let last = i + 1 == s.pile.len();
    let width = room.width;
    // Under the round corners of a page that has arrived lies the same ground. It goes at once when the page leaves.
    let ground = layer()
        .key(format!("ground {i}"))
        .fill(look.ground)
        .transition(Transition::opacity())
        .transition_motion(swift(0.1), Anim::INSTANT)
        .enter_delay(0.45)
        .hidden(leaf.held)
        .inert();
    Some([
        ground,
        layer()
            .key(format!("{i} {:?}", leaf.page))
            // It stays whole until it has left.
            .transition(Transition::offset(width, 0.0).fade_last(0.01))
            .transition_motion(REST, REST)
            .live_offset(leaf.pull.smooth(REST))
            .child(beneath(s, layer().key("in"), i + 1).child(under(page, room, !last)).children((!last).then(|| shade(look, "shade".into()))))
            .on_back_gesture(move |s: &mut State, event: BackGestureEvent, tx: &mut Tx| {
                let Some(leaf) = s.pile.last_mut().filter(|_| last) else { return false };
                match event {
                    BackGestureEvent::Started { .. } => {
                        leaf.held = true;
                    }
                    BackGestureEvent::Progressed { progress, .. } => {
                        leaf.pull.set([width * 0.35 * progress, 0.0]);
                    }
                    BackGestureEvent::Cancelled => {
                        leaf.held = false;
                        leaf.pull.set([0.0, 0.0]);
                    }
                    BackGestureEvent::Committed => drop(s.back(tx)),
                }
                true
            }),
    ])
}

/// A page with a heading that moves up beside the round button.
fn plain(s: &State, look: &'static Look, room: Room, record: &Arc<Record>, i: usize, leaf: &Leaf) -> Option<El> {
    let (name, change, more, content) = match &leaf.page {
        Page::Project(key) => {
            let project = record.project(key)?;
            (project.name.to_string(), Some(key.clone()), Some(trail(s, look, &project)), one(s, look, record, &project))
        }
        Page::Piece(id) => {
            let piece = record.piece(id)?;
            (piece.name.to_string(), None, None, history(s, look, record, &piece))
        }
        Page::Computers => ("Computers".to_string(), None, None, computers(s, look, record)),
        Page::Chat(_) => return None,
    };
    // Small, the name has to fit between the round button and the ones at the right.
    let wide = (room.width - 2.0 * room.side).min((room.width - 195.0) / SMALL);
    let lines = (measure(&name, &[], look::HEAD, Some(wide)).1 / LINE).round().clamp(1.0, 2.0);
    let tall = LINE * (lines - 1.0);
    leaf.head.tall.set(tall);
    let mut title = heading(&leaf.head, room, tall).child(text(name.clone()).font(look::HEAD).color(look.ink).w(wide).max_lines(2));
    if let Some(key) = change {
        title = title.touched("name").label("Change the project").on_press(move |s: &mut State, _: &mut Tx| s.ask(Sheet::Change(key.clone()), &name));
    }
    let list = column(room, RISE + tall, col().w_full().px(room.side - 16.0).child(content)).key(format!("list {i}")).on_scroll_offset_state(move |s: &mut State, at: ScrollPos, tx: &mut Tx| {
        s.brake.on(&format!("list {i}"), &at, tx);
        if let Some(leaf) = s.pile.get(i) {
            leaf.head.rise(at.offset[1], 0.0);
        }
        tx.live_only();
    });
    let back = round(s, look, "back", "Back", &icons::ARROW_BACK, false).pin(Some(room.side), Some(room.top + 6.0), None, None).on_press(|s: &mut State, tx: &mut Tx| {
        s.back(tx);
    });
    let mut page = paper(look, room).children(white(look, room, &leaf.head, LOOSE)).child(list).children(rim(look, room)).child(el().pin(Some(0.0), Some(room.top), Some(0.0), None).h(0.0).child(title)).child(back);
    if let Some(more) = more {
        page = page.child(more.pin(None, Some(room.top + 6.0), Some(room.side), None));
    }
    Some(page)
}

/// What floats over the foot of every page.
fn foot(s: &State, look: &'static Look, room: Room, record: &Arc<Record>) -> El {
    // It stays the same one, whatever pages come and go beneath it.
    let mut all = layer().key("foot");
    // Android's three buttons stand over the page, and stay readable there.
    if room.below >= 40.0 {
        let clear = look.panel.alpha(0.0);
        all = all.child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(room.below * 1.5).linear_gradient(PI, vec![(0.0, clear), (0.4, look.panel.alpha(0.9)), (1.0, look.panel)]).inert());
    }
    if s.search.is_some() && s.pile.is_empty() {
        return all;
    }
    let picking = !s.picked.is_empty() || s.done.is_some();
    if s.tab == PROJECTS && s.pile.is_empty() && !picking {
        all = all.child(fresh(s, look, room));
    }
    let part = if picking { tools(s, look, room, record).key("tools") } else { dock(s, look, room, record).key("dock") };
    all.child(part.transition(Transition::offset(0.0, 2.0 * (dock::HEIGHT + room.below))).transition_motion(MOVE, swift(0.25)))
}

/// The button for a new project. Once the list is scrolled only its sign stays.
fn fresh(s: &State, look: &Look, room: Room) -> El {
    let small = s.away[PROJECTS];
    let wide = measure("New project", &[], look::TITLE, None).0 + 16.0;
    let word = el().animated_width(if small { 0.0 } else { wide }, MOVE).clip_x().child(text("New project").font(look::TITLE).color(look.on_primary).nowrap().pl(12.0).pr(4.0));
    row()
        .touched("fresh")
        .role("button")
        .label("New project")
        .pin(None, None, Some(room.side), Some(room.below + dock::HEIGHT + 20.0))
        .h(56.0)
        .px(16.0)
        .center()
        .radius(if s.touch.on("fresh") { 12.0 } else { 16.0 })
        .motion(MOVE_FAST)
        .fill(look.primary)
        .press(look.on_primary.alpha(0.1))
        .shadow(4.0, 12.0, look.lift)
        .origin(1.0, 1.0)
        .transition(Transition::scale(0.6).combined(Transition::opacity()))
        .transition_motion(MOVE_FAST, swift(0.15))
        .child(icon(&icons::ADD, 24.0).color(look.on_primary))
        .child(word)
        .on_press(|s: &mut State, _: &mut Tx| s.ask(Sheet::New, ""))
}
