//! What the screen shows, and how it changes.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use rune::time::Instant;
use std::time::Duration;

use chrono::NaiveDate;
use rune::{Haptic, HapticOutcome, Live, ScrollGlide, ScrollPos, TextEdit, Tx, VelocityTracker};

use crate::base::base;
use crate::days::Grow;
use crate::dock::Mark;
use crate::feel::{Brake, FADE, REST, Touch};
use crate::link::Lines;
use crate::look::look;
use crate::meet::{Flight, Meeting};
use crate::projects::Past;
use crate::record::{Piece, Record, day_of};
use crate::search::Sieve;
use crate::side::Shelf;

/// The three pages that lie side by side.
pub const HOME: usize = 0;
pub const TIMELINE: usize = 1;
pub const PROJECTS: usize = 2;

/// A page that lies over the three.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Project(String),
    Piece(String),
    Computers,
    /// The conversation an entry was made from.
    Chat(String),
}

/// Where a panel lies over the pages. What it covers isn't painted: a straight cut moves along with the panel, and what is inside the cut moves back by as much.
pub struct Cut {
    pub there: Live<[f32; 2]>,
    pub back: Live<[f32; 2]>,
}

impl Cut {
    pub fn new() -> Self {
        Self { there: Live::new([0.0; 2]), back: Live::new([0.0; 2]) }
    }

    pub fn set(&self, at: [f32; 2]) {
        self.there.set(at);
        self.back.set(at.map(|way| -way));
    }

    pub fn snap(&self, at: [f32; 2]) {
        self.there.snap(at);
        self.back.snap(at.map(|way| -way));
    }
}

/// A page on the pile, with its own heading.
pub struct Leaf {
    pub page: Page,
    pub head: Head,
    /// How far a finger has pulled it back.
    pub pull: Live<[f32; 2]>,
    /// A finger is pulling it.
    pub held: bool,
}

/// A drawer that comes up from below.
#[derive(Clone, PartialEq, Debug)]
pub enum Sheet {
    /// Everything said in a conversation, to jump to.
    Outline(String),
    /// One message, to pick out words.
    Said(String),
    /// What was done between two messages of a conversation.
    Steps(String, usize),
    /// What was asked for in a conversation of a computer.
    Tasks(String, String),
    /// Getting to know a computer.
    Meet,
    /// What can be changed about a project, or about a computer.
    Change(String),
    New,
    /// Where the picked work belongs.
    Goal,
    /// The person's own part of what the computers are told.
    Words,
    /// What the newest version brought.
    Fresh,
}

/// A page inside a drawer, one step further in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Detail {
    /// One step of a conversation.
    Step,
    Name,
    Looks,
    Others,
}

/// What was just done with everything that was picked, for as long as it can be undone.
pub struct Done {
    pub says: String,
    pub undo: Rc<dyn Fn()>,
    until: Instant,
}

type Act = Rc<dyn Fn(&mut State, &mut Tx)>;

#[derive(Default)]
pub struct State {
    pub record: Option<Arc<Record>>,
    pub lines: Lines,
    /// This minute, in seconds since 1970.
    pub now: i64,
    /// How wide the screen is.
    pub width: Cell<f32>,
    /// The width last seen, the width of the whole window, and how much larger than usual everything is shown.
    pub zoom: Cell<(f32, f32, f32)>,
    /// The page in front.
    pub tab: usize,
    /// Where the pages are gliding to after a tap.
    bound: Option<usize>,
    pub pile: Vec<Leaf>,
    /// Everything that is unfolded.
    pub open: HashSet<String>,
    pub trip: Option<Trip>,
    /// The line that the last trip led to, and its number.
    pub came: (String, u32),
    /// How the sidebar stands.
    pub side: Shelf,
    /// What is being looked for in it.
    pub seek: Option<TextEdit>,
    /// How many more rows its list shows.
    pub many: usize,
    /// How fast a finger moves it.
    pub speed: VelocityTracker<f32>,
    /// The calendar is open.
    pub days: Shelf,
    /// The month it shows, counted from the oldest one.
    pub turned: usize,
    pub sheet: Option<Sheet>,
    pub meeting: Option<Meeting>,
    /// The person wants to paste the address of a computer.
    pub asked: bool,
    pub flight: Option<Flight>,
    pub detail: Option<Detail>,
    /// The sheet has arrived once.
    pub risen: bool,
    /// Its content is scrolled further than the sheet itself can rise. Only then it is cut round.
    pub deep: bool,
    /// What is being typed into a sheet, and when that was.
    pub words: TextEdit,
    pub typed: Option<Instant>,
    /// What is being looked for, while the search is open.
    pub search: Option<TextEdit>,
    /// Whether its field has reached its whole width.
    pub wide: bool,
    /// What each page is narrowed down to, and whether the card for that is open.
    pub sieves: [Sieve; 3],
    pub menu: bool,
    /// Conversations, the names of their steps and what these gave back, as far as computers have told.
    pub chats: std::collections::HashMap<String, crate::chat::Heard<crate::chat::Chat>>,
    /// What became of the wishes for lists of tasks, by the computer and the conversation.
    pub listing: std::collections::HashMap<String, crate::tasks::Listing>,
    pub titles: std::collections::HashMap<String, crate::chat::Step>,
    pub boxes: std::collections::HashMap<String, crate::chat::Heard<Vec<(String, String)>>>,
    pub reader: crate::chat::Reader,
    /// The words for which something was last looked up.
    pub sought: String,
    /// The day at the top of the timeline.
    pub month: Option<NaiveDate>,
    /// How far back the projects look.
    pub past: Past,
    /// The projects, or the pieces of work, that something is to be done with.
    pub picked: Vec<String>,
    pub done: Option<Done>,
    /// The computer that was just removed, and until when it can be brought back.
    pub leaving: Option<(String, Instant)>,
    /// Until when the bar shows the name of the page in front.
    named: Option<Instant>,
    /// Since when the app is in front.
    front: Option<Instant>,
    /// Long enough in front that every computer that is awake would have answered.
    pub waited: bool,
    /// The cards of the first page have spread out.
    pub fanned: bool,
    /// Which pages are scrolled away from their top.
    pub away: [bool; 3],
    pub glide: Glide,
    pub brake: Brake,
    pub touch: Touch,
    pub holding: Option<(Instant, Act)>,
    /// Something on the screen is on its way: [`crate::feel::loader`].
    pub loading: Cell<bool>,
    /// How often its shape has changed.
    pub step: u32,
    stepped: Option<Instant>,
}

/// A piece of work on its way from Home to its place on the timeline.
pub struct Trip {
    pub line: String,
    /// When it set out. Until then the timeline gets ready out of sight.
    pub since: Option<Instant>,
}

/// How long the pages lie over each other for it.
const TRIP: Duration = Duration::from_secs(1);

/// What follows the finger in every frame, without the page being built anew.
pub struct Glide {
    /// The page in front, with the way to the next one.
    pub at: Live<f32>,
    /// How far the sheet has come up, from 0 to 1.
    pub up: Live<f32>,
    /// How large the pages behind it still are.
    pub back: Live<f32>,
    /// How much of the sidebar shows, from 0 to 1, and how far that is.
    pub side: Live<f32>,
    pub shelf: Cut,
    /// The same for a sheet, which comes from below.
    pub over: Cut,
    /// Home while a piece of work travels to the timeline: how far it is held back, and how much of both pages shows.
    pub held: Live<[f32; 2]>,
    pub seen: [Live<f32>; 2],
    pub days: Grow,
    pub heads: [Head; 3],
    pub tabs: [Tab; 3],
    pub mark: Rc<Mark>,
}

/// The picture of a tab: a filled one in front, an outline elsewhere, and both on the way.
pub struct Tab {
    pub line: Live<f32>,
    pub full: Live<f32>,
    pub size: Live<f32>,
}

impl Default for Tab {
    fn default() -> Self {
        Self { line: Live::new(1.0), full: Live::new(0.0), size: Live::new(1.0) }
    }
}

impl Tab {
    /// `off`: how far its page lies to the side, in pages.
    fn lay(&self, off: f32) {
        let near = 1.0 - off.abs().min(1.0);
        self.line.set((2.0 - 2.0 * near).min(1.0));
        self.full.set(near);
        self.size.set(1.0 + 0.6 * near * (1.0 - near));
    }
}

impl Default for Glide {
    fn default() -> Self {
        let glide = Self { at: Live::new(0.0), up: Live::new(0.0), back: Live::new(1.0), side: Live::new(0.0), shelf: Cut::new(), over: Cut::new(), held: Live::new([0.0, 0.0]), seen: [Live::new(1.0), Live::new(1.0)], days: Default::default(), heads: Default::default(), tabs: Default::default(), mark: Default::default() };
        glide.across(0.0);
        glide
    }
}

/// The heading of a page. It is large while the page is at its top, and moves up beside the round button when the page is scrolled.
pub struct Head {
    up: Cell<f32>,
    /// How much taller than one line it is.
    pub tall: Cell<f32>,
    pub place: Live<[f32; 2]>,
    pub size: Live<f32>,
    pub seen: Live<f32>,
    /// How far the white sheet of its page has risen.
    pub sheet: Live<[f32; 2]>,
}

impl Default for Head {
    fn default() -> Self {
        Self { up: Cell::new(0.0), tall: Cell::new(0.0), place: Live::new([0.0, 0.0]), size: Live::new(1.0), seen: Live::new(1.0), sheet: Live::new([0.0, 0.0]) }
    }
}

/// How far a page rises before its list scrolls under the heading.
pub const RISE: f32 = 49.0;
/// The small heading against the large one.
pub const SMALL: f32 = 0.6;

impl Head {
    /// Its page was scrolled. `off`: how far the page lies to the side, in pages.
    pub fn rise(&self, offset: f32, off: f32) {
        let far = RISE + self.tall.get();
        self.sheet.set([0.0, -offset.min(far)]);
        let up = (offset / far).clamp(0.0, 1.0);
        if self.up.replace(up) != up {
            self.lay(off);
        }
    }

    fn lay(&self, off: f32) {
        let up = self.up.get();
        self.place.set([56.0 * (1.0 - (1.0 - up).powi(3)) + 72.0 * off, -(53.0 + self.tall.get() / 2.0) * up]);
        self.size.set(1.0 - (1.0 - SMALL) * (1.0 - (1.0 - up).powi(2)));
        self.seen.set((1.0 - 2.0 * off.abs()).max(0.0));
    }
}

impl Glide {
    /// The pages were pulled to the side.
    pub fn across(&self, at: f32) {
        self.at.set(at);
        for (page, head) in self.heads.iter().enumerate() {
            head.lay(page as f32 - at);
            self.tabs[page].lay(page as f32 - at);
        }
        self.mark.lay(at);
    }
}

/// The scrolling list of a page.
pub const LISTS: [&str; 3] = ["home", "timeline", "projects"];
pub const PAGER: &str = "pager";
/// What moves the pages over each other while a piece of work travels: a small list that nobody sees, for its frames.
pub const WAY: &str = "way";
const NAMED: Duration = Duration::from_millis(1500);
const STEP: Duration = Duration::from_millis(650);
const UNDO: Duration = Duration::from_secs(6);
const WAIT: Duration = Duration::from_secs(6);

impl State {
    /// Everything there is, once it is known.
    pub fn record(&self) -> Option<&Record> {
        self.record.as_deref()
    }

    /// What is being worked on right now.
    pub fn current(&self) -> Option<&Arc<Piece>> {
        self.record()?.current(self.now)
    }

    pub fn named(&self) -> bool {
        self.named.is_some()
    }

    fn name(&mut self, tx: &mut Tx) {
        self.named = Some(Instant::now() + NAMED);
        tx.wake_after(NAMED);
    }

    /// The pages moved to the side, by a finger or on their own.
    pub fn moved(&mut self, at: f32, finger: bool, tx: &mut Tx) {
        if self.under_way() {
            if !finger {
                return tx.live_only();
            }
            self.trip = None;
        }
        self.glide.across(at);
        let near = (at.round().max(0.0) as usize).min(PROJECTS);
        if self.bound.is_some_and(|bound| (bound as f32 - at).abs() < 0.01) {
            self.bound = None;
        }
        if near != self.tab && self.bound.is_none() {
            self.tab = near;
            self.name(tx);
            tx.haptic(Haptic::Selection);
        } else {
            tx.live_only();
        }
    }

    /// A page's list was scrolled.
    pub fn scrolled(&mut self, page: usize, at: &ScrollPos, tx: &mut Tx) {
        let offset = at.offset[1];
        self.brake.on(LISTS[page], at, tx);
        self.glide.heads[page].rise(offset, page as f32 - self.glide.at.get());
        let away = offset > 120.0;
        if std::mem::replace(&mut self.away[page], away) == away {
            tx.live_only();
        }
    }

    /// Goes to one of the three pages, or to the top of the one that is already there.
    pub fn go(&mut self, page: usize, tx: &mut Tx) {
        self.trip = None;
        self.look_for(false);
        if self.tab == page && self.pile.is_empty() {
            tx.scroll_to_with(LISTS[page], 0.0, 0.0, REST);
            return;
        }
        self.pile.clear();
        self.picked.clear();
        if self.tab != page {
            self.tab = page;
            self.bound = Some(page);
            self.name(tx);
            tx.scroll_to_with(PAGER, self.width.get() * page as f32, 0.0, REST);
        }
    }

    /// Whether the two pages lie over each other.
    pub fn under_way(&self) -> bool {
        self.trip.as_ref().is_some_and(|trip| trip.since.is_some())
    }

    /// Lets a piece of work fly from Home to its place on the timeline. First the timeline goes there and unfolds it, out of sight.
    pub fn travel(&mut self, piece: &Piece, tx: &mut Tx) {
        if self.trip.is_some() {
            return;
        }
        self.look_for(false);
        self.picked.clear();
        self.reveal(piece);
        tx.instant();
        self.land(piece, tx);
        tx.scroll_to_instant(WAY, 0.0, 0.0);
        self.trip = Some(Trip { line: piece.line.clone(), since: None });
        tx.wake_after(Duration::from_millis(20));
    }

    /// Lets the piece of work set out once the timeline is ready, and ends its trip.
    fn travels(&mut self, tx: &mut Tx) -> bool {
        let Some(trip) = &mut self.trip else { return false };
        match trip.since {
            None => {
                trip.since = Some(Instant::now());
                self.came = (trip.line.clone(), self.came.1 + 1);
                self.tab = TIMELINE;
                self.name(tx);
                self.along(0.0);
                let width = self.width.get();
                self.glide.held.snap([width, 0.0]);
                tx.scroll_to_instant(PAGER, width, 0.0);
                tx.scroll_to_glide(WAY, 1000.0, 0.0, ScrollGlide::new().spring(FADE).pre_jump(false));
                tx.wake_after(TRIP);
                true
            }
            Some(since) if since + TRIP <= Instant::now() => {
                self.trip = None;
                true
            }
            Some(_) => false,
        }
    }

    /// How far the trip has come, from 0 to 1. Headings and bar move as if a finger had moved the pages.
    pub fn along(&mut self, x: f32) {
        if self.under_way() {
            self.glide.across(x);
            self.glide.seen[HOME].set(1.0 - x);
            self.glide.seen[TIMELINE].set(x);
            if x > 0.999 {
                self.glide.held.snap([0.0, 0.0]);
            }
        }
    }

    /// Unfolds a piece of work on the timeline, and drops the filter if it hides the piece.
    fn reveal(&mut self, piece: &Piece) {
        // What is still going on is unfolded by itself: its mark says that it was closed.
        if !self.open.remove(&format!("-{}", piece.line)) {
            self.open.insert(piece.line.clone());
        }
        if !self.sieves[TIMELINE].has(look(false), piece) {
            self.sieves[TIMELINE] = Sieve::default();
        }
    }

    /// Goes to a piece of work on the timeline and unfolds it there.
    pub fn visit(&mut self, piece: &Piece, tx: &mut Tx) {
        self.reveal(piece);
        if self.tab == TIMELINE && self.pile.is_empty() { self.look_for(false) } else { self.go(TIMELINE, tx) }
        self.land(piece, tx);
    }

    /// Puts a piece of work at the top of the timeline.
    fn land(&self, piece: &Piece, tx: &mut Tx) {
        let first = self.record.as_ref().is_some_and(|record| {
            let days = self.sieves[TIMELINE].days(look(false), record);
            days.iter().any(|day| day.pieces.first().is_some_and(|first| first.line == piece.line))
        });
        tx.scroll_key_to(format!("day {}/{}", day_of(piece.start), piece.line), if first { 4.0 } else { 12.0 });
    }

    /// Lays a page over the others.
    pub fn show(&mut self, page: Page) {
        self.picked.clear();
        if self.pile.last().map(|leaf| &leaf.page) != Some(&page) {
            self.pile.push(Leaf { page, head: Head::default(), pull: Live::new([0.0, 0.0]), held: false });
        }
    }

    /// Opens the search of the page with an empty field, or closes it.
    pub fn look_for(&mut self, on: bool) {
        self.wide &= on && self.search.is_some();
        self.menu = false;
        self.search = on.then(|| TextEdit::new(""));
        if on {
            // A page that lies on top, such as a project, would hide it.
            self.pile.clear();
            self.picked.clear();
        } else {
            // Home can only be narrowed down while something is searched there.
            self.sieves[HOME] = Sieve::default();
        }
    }

    /// Opens a sheet, with these words in its field.
    pub fn ask(&mut self, sheet: Sheet, words: &str) {
        self.sheet = Some(sheet);
        self.detail = None;
        self.risen = false;
        self.glide.up.set(0.0);
        self.glide.over.snap([0.0; 2]);
        self.words = TextEdit::new(words);
        self.typed = None;
    }

    /// Unfolds something, or folds it again.
    pub fn turn(&mut self, key: &str) {
        if !self.open.remove(key) {
            self.open.insert(key.into());
        }
    }

    /// Picks something, or lets go of it again.
    pub fn pick(&mut self, id: &str, tx: &mut Tx) {
        self.done = None;
        match self.picked.iter().position(|other| other == id) {
            Some(at) => drop(self.picked.remove(at)),
            None => self.picked.push(id.into()),
        }
        tx.haptic(Haptic::Selection);
    }

    /// Says what was done with everything that was picked, and lets the person take it back for a while.
    pub fn finish(&mut self, says: impl Into<String>, undo: impl Fn() + 'static, tx: &mut Tx) {
        self.picked.clear();
        self.done = Some(Done { says: says.into(), undo: Rc::new(undo), until: Instant::now() + UNDO });
        tx.wake_after(UNDO);
        tx.haptic(Haptic::Notify(HapticOutcome::Success));
    }

    /// Goes back by one step. False when there is nothing to go back to.
    /// Whether Back has something to close before the app is left.
    pub fn closes(&self) -> bool {
        self.sheet.is_some() || self.menu || self.detail.is_some() || self.days.here() || self.side.here() || self.search.is_some() || self.tab != HOME || !self.pile.is_empty() || !self.picked.is_empty()
    }

    /// Puts away whatever lies over the pages.
    pub fn clear(&mut self, tx: &mut Tx) {
        tx.animated();
        self.menu = false;
        self.detail = None;
        if self.days.here() {
            self.fold(tx);
        }
        if self.sheet.is_some() {
            self.shut(tx);
        }
        if self.side.here() {
            self.seek = None;
            self.shelve(false, tx);
        }
    }

    pub fn back(&mut self, tx: &mut Tx) -> bool {
        // Rune lets what no finger started jump to its place, and the Back button is no finger.
        tx.animated();
        if self.sheet.is_none() && self.reader.shut() {
            return true;
        }
        if std::mem::take(&mut self.menu) || self.detail.take().is_some() {
            return true;
        }
        if self.days.here() {
            self.fold(tx);
            return true;
        }
        if self.sheet.is_some() {
            self.shut(tx);
            return true;
        }
        if self.side.here() {
            if self.seek.take().is_none() {
                self.shelve(false, tx);
            }
            return true;
        }
        if self.pile.pop().is_some() || !std::mem::take(&mut self.picked).is_empty() {
            return true;
        }
        if self.search.is_some() {
            self.look_for(false);
            return true;
        }
        let home = self.tab == HOME;
        if !home {
            self.go(HOME, tx);
        }
        !home
    }
}

/// Takes what changed since the last time. True when the screen has to be drawn anew.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let base = base();
    let mut new = s.touch.settle() | s.travels(tx) | s.left() | s.folded() | s.heard(tx) | s.landed(tx);
    s.listen(tx);
    s.restart(tx);
    new |= s.told();
    new |= s.finds(tx);
    if let Some((link, scanned)) = base.code() {
        s.meet(&link, scanned);
        new = true;
    }
    let record = base.record();
    if record.as_ref().map(Arc::as_ptr) != s.record.as_ref().map(Arc::as_ptr) {
        s.record = record;
        new = true;
    }
    if *base.link.lines.borrow() != s.lines {
        s.lines = base.link.lines.borrow().clone();
        new = true;
    }
    let now = chrono::Utc::now().timestamp();
    if now / 60 != s.now / 60 {
        s.now = now;
        new = true;
    }
    tx.wake_after(Duration::from_secs(60 - now.rem_euclid(60) as u64));
    let passed = Instant::now();
    match s.front {
        None => {
            s.front = Some(passed);
            tx.wake_after(Duration::from_millis(60));
            tx.wake_after(WAIT);
        }
        Some(front) => {
            new |= !std::mem::replace(&mut s.fanned, true);
            new |= front + WAIT <= passed && !std::mem::replace(&mut s.waited, true);
        }
    }
    if s.loading.get() {
        if s.stepped.is_none_or(|since| since + STEP <= passed) {
            s.stepped = Some(passed);
            s.loading.set(false);
            s.step += 1;
            new = true;
        }
        tx.wake_after(STEP);
    }
    if s.named.is_some_and(|until| until <= passed) {
        s.named = None;
        new = true;
    }
    if s.done.as_ref().is_some_and(|done| done.until <= passed) {
        s.done = None;
        new = true;
    }
    let looking = s.pile.iter().any(|leaf| matches!(leaf.page, Page::Computers));
    if s.leaving.as_ref().is_some_and(|(_, until)| *until <= passed || !looking) {
        s.leave();
        new = true;
    }
    if s.holding.as_ref().is_some_and(|(until, _)| *until <= passed) {
        let (_, act) = s.holding.take().expect("just looked");
        tx.haptic(Haptic::Notify(HapticOutcome::Success));
        act(s, tx);
        new = true;
    }
    if new {
        // What time or a computer brings moves like what a finger starts.
        tx.animated();
    }
    new
}
