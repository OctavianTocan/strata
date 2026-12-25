//! What comes up from below: changing a project, a new one, the person's own words, what is new.
//!
//! A sheet is one long scroll with three places to stop: gone, half way up, and full. So one
//! finger can pull it up, read on, and throw it away again without letting go.

use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use rune::time::Instant;
use std::time::Duration;

use rune::{
    Align, Autocapitalize, Color, El, EnterKeyHint, Haptic, Icon, ImpactStrength, OverscrollBehavior, ScrollPos, ScrollSnapAlign, ScrollSnapAxis, ScrollSnapStop,
    ScrollSnapType, ScrollSource, ScrollSpec, TextEdit, Transition, Tx, col, el, icon, row, text, text_input,
};

use crate::base::base;
use crate::computers;
use crate::feel::{self, Feel, MOVE_FAST, Press, REST, bar, main, on_shape, pair, quiet, swap};
use crate::frame::Room;
use crate::icons;
use crate::look::{self, Dated, Look, Tint};
use crate::record::{Project, Record, day_of};
use crate::shapes;
use crate::state::{Detail, Sheet, State};
use crate::store::{self, Wanted};

const KEY: &str = "sheet";
const ROUND: f32 = 40.0;
/// How much of the screen a sheet takes at first.
pub const HALF: f32 = 0.55;
/// How far below the top of the page it stands when it is all the way up.
pub const TOP: f32 = 14.0;
/// How long nobody has to type until the words are kept.
const PAUSE: Duration = Duration::from_millis(1500);
const COLORS: [&str; 10] = ["Peach", "Green", "Purple", "Yellow", "Teal", "Blue", "Red", "Olive", "Pink", "Grey"];

/// Nothing is seen beside or below a sheet that is as wide as the window, so what it covers needs no painting.
pub fn low(room: Room, typing: f32) -> bool {
    typing == 0.0 && room.width <= 640.0
}

/// The open sheet, and the shade it puts over the page.
pub fn sheet(s: &State, look: &'static Look, room: Room, typing: f32, record: &Arc<Record>) -> Option<El> {
    let (title, body) = inside(s, look, record, s.sheet.as_ref()?)?;
    let top = room.top + TOP;
    let tall = room.height - top - typing;
    // What can be long and is looked through opens in full height.
    let full = matches!(s.sheet, Some(Sheet::Outline(_)));
    let rest = if full { tall } else { (room.height * HALF).min(tall) };
    let side = ((room.width - 640.0) / 2.0).max(0.0);
    let stop = |key: &'static str, y: f32| {
        el().key(key).absolute(0.0, y).size(1.0, 1.0).scroll_snap_align(ScrollSnapAlign::Start).scroll_snap_stop(ScrollSnapStop::Always)
    };
    let clear = el()
        .w_full()
        .h(tall)
        .a11y_hidden()
        .on_press(|s: &mut State, tx: &mut Tx| s.shut(tx))
        .child(stop("sheet away", 0.0))
        .child(stop("sheet half", rest));
    let panel = col()
        .key("sheet full").kept(true)
        .w_full()
        .min_h(if full { tall } else { 0.0 })
        .fill(look.panel)
        .corners([ROUND, ROUND, 0.0, 0.0])
        .scroll_snap_align(ScrollSnapAlign::Start)
        .scroll_snap_stop(ScrollSnapStop::Always)
        .on_press(|_: &mut State, _: &mut Tx| ())
        .child(head(s, look, title))
        .child(body)
        .pb(if typing > 0.0 { 12.0 } else { (room.below + 8.0).max(28.0) });
    let whole = col()
        .key(KEY)
        .role("dialog")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .scroll_snap_type(ScrollSnapType::Mandatory(ScrollSnapAxis::Y))
        .overscroll_behavior(OverscrollBehavior::None)
        .on_layout_tx(move |s: &mut State, _, tx| {
            if !s.risen {
                tx.scroll_to_with(KEY, 0.0, rest, REST);
            }
        })
        .on_scroll_offset_state(move |s: &mut State, at, tx| s.slid(at, rest, tx))
        .child(clear)
        .child(panel);
    let shade = if low(room, typing) { layer("sheet shade").live_offset(&s.glide.over.there) } else { layer("sheet shade") };
    let shade = shade.fill(look.scrim).live_opacity(&s.glide.up).a11y_hidden().on_press(|s: &mut State, tx: &mut Tx| s.shut(tx));
    let place = el().pin(Some(side), Some(top), Some(side), Some(typing)).clip_corners(if s.deep { [ROUND, ROUND, 0.0, 0.0] } else { [0.0; 4] }).child(whole);
    Some(layer("sheets").transition(Transition::none()).child(shade).child(place))
}

fn layer(key: &'static str) -> El {
    el().key(key).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// The handle, and the row with the title that stays while the rest moves under it.
fn head(s: &State, look: &Look, title: String) -> El {
    let deep = s.detail.is_some();
    let (label, picture) = if deep { ("Back", &icons::ARROW_BACK) } else { ("Close", &icons::CLOSE) };
    let leave = el()
        .key("sheet leave")
        .role("button")
        .label(label)
        .size(48.0, 48.0)
        .center()
        .radius(24.0)
        .ink(look.ink, 48.0)
        .touched("sheet leave")
        .on_press(|s: &mut State, tx: &mut Tx| if s.detail.take().is_none() { s.shut(tx) })
        .child(swap(label, 0.0, icon(picture, 24.0).color(look.ink)));
    let name = text(title.clone()).font(look::SHEET).color(look.ink).align(Align::Center).max_lines(2);
    col()
        .w_full()
        .sticky_top(0.0)
        .paint_order(1)
        .fill(look.panel)
        .corners([ROUND, ROUND, 0.0, 0.0])
        .child(el().w_full().h(12.0).pt(8.0).center().child(el().size(36.0, 4.0).radius(2.0).fill(look.edge)))
        .child(row().w_full().min_h(56.0).px(8.0).py(8.0).items_center().child(leave).child(swap(title, if deep { 1.0 } else { -1.0 }, name.w_full()).grow(1.0)).child(el().size(48.0, 48.0)))
}

/// What the sheet says at its top, and what is in it.
fn inside(s: &State, look: &'static Look, record: &Arc<Record>, sheet: &Sheet) -> Option<(String, El)> {
    Some(match sheet {
        Sheet::Words => ("Your own words".into(), words(s, look, record)),
        Sheet::New => ("New project".into(), new(s, look)),
        Sheet::Meet => (String::new(), s.meeting.as_ref()?.sheet(s, look)),
        Sheet::Goal => ("Which project is it a part of?".into(), goal(s, look, record)),
        Sheet::Fresh => ("What’s new".into(), fresh(s, look)),
        Sheet::Outline(key) => {
            let glass = el().absolute(30.0, 14.0).inert().child(icon(&icons::SEARCH, 24.0).color(look.soft));
            let field = field(s, look, "Words from a message", (1, 1), false).pl(48.0).radius(26.0).fill(look.card);
            let words = el().w_full().px(16.0).pb(12.0).child(field).child(glass);
            ("Conversation outline".into(), col().w_full().child(words).child(crate::chat::outline(s, look, record, key)))
        }
        Sheet::Said(said) => ("Select text".into(), crate::chat::picking(look, said)),
        Sheet::Tasks(host, key) => (crate::tasks::told(record.tasks(host, key)), crate::tasks::list(s, look, record, host, key)),
        Sheet::Steps(key, i) => {
            let deep = matches!(s.detail, Some(Detail::Step));
            let (title, body) = if deep { crate::chat::step(s, look, key, *i)? } else { crate::chat::steps(s, look, key, *i)? };
            (title, if deep { swap("sheet step", 1.0, body) } else { swap("sheet steps", -1.0, body) }.w_full())
        }
        Sheet::Change(key) => {
            let thing = Thing::of(s, look, record, key)?;
            let (title, name, way, body) = match (&s.detail, &thing.project) {
                (Some(Detail::Name), _) => ("Rename".into(), "sheet name", 1.0, rename(s, look, &thing)),
                (Some(Detail::Looks), _) => ("Icon and colour".into(), "sheet looks", 1.0, looks(s, look, &thing)),
                (Some(Detail::Others), Some(project)) => ("Which one is the same project?".into(), "sheet others", 1.0, others(s, look, record, project)),
                _ => (thing.name.clone(), "sheet choices", -1.0, choices(s, look, record, &thing)),
            };
            (title, swap(name, way, body).w_full())
        }
    })
}

/// A place to write in. `lines` are the fewest and the most it shows at once.
fn field(s: &State, look: &Look, hint: &str, lines: (usize, usize), now: bool) -> El {
    let tall = |lines: usize| lines as f32 * 24.0 + 28.0;
    let field = text_input(&s.words, look::BODY_LARGE)
        .key("field")
        .label(hint)
        .placeholder(hint, look.muted)
        .color(look.ink)
        .caret_color(look.primary).selection_color(look.primary.alpha(0.28))
        .w_full()
        .min_h(tall(lines.0))
        .max_h(tall(lines.1))
        .px(16.0)
        .py(14.0)
        .radius(20.0)
        .fill(look.fill)
        .autocapitalize(Autocapitalize::Sentences)
        .enter_key_hint(EnterKeyHint::Done)
        .on_edit(|s: &mut State| {
            s.typed = Some(Instant::now());
            base().run.spawn(async {
                n0_future::time::sleep(PAUSE).await;
                base().wake();
            });
            &mut s.words
        });
    let field = if lines.1 == 1 { field.single_line() } else { field };
    if now { field.on_mount(|_: &mut State, tx: &mut Tx| tx.focus_when_shown("field", false)) } else { field }
}

/// What the person tells the model that writes the titles.
fn words(s: &State, look: &Look, record: &Record) -> El {
    let named = |old: bool| {
        let other = record.hosts.iter().filter(|host| if old { host.wish.is_none() } else { host.wish.as_ref().is_some_and(|wish| wish.text != record.wish.text) });
        let names: Vec<String> = other.map(|host| record.computer(&host.id)).collect();
        (names.len(), names.join(" and "))
    };
    let (waiting, old) = (named(false), named(true));
    let waiting = (waiting.0 > 0).then(|| format!("{} will get them on the next connection.", waiting.1));
    let old = (old.0 > 0).then(|| format!("{} {} a newer Strata first.", old.1, if old.0 == 1 { "needs" } else { "need" }));
    col()
        .w_full()
        .gap(16.0)
        .px(12.0)
        .child(quiet("Strata keeps them in mind when it writes titles, descriptions and names.", look).wrap().px(8.0))
        .child(field(s, look, "Write in the first person. No jargon. Say what I should do next.", (4, 10), false))
        .children(waiting.into_iter().chain(old).map(|words| quiet(words, look).wrap().px(8.0)))
}

fn new(s: &State, look: &Look) -> El {
    let able = !s.words.text.trim().is_empty();
    col()
        .w_full()
        .gap(12.0)
        .px(16.0)
        .child(quiet("Say what it is about. It gets its name, its icon and everything you already did for it.", look).wrap().px(8.0))
        .child(field(s, look, "Everything about moving to a new flat", (2, 5), true).on_submit(create))
        .child(main(s, look, "create", "Create", None, able).on_press(create))
}

fn create(s: &mut State, tx: &mut Tx) {
    let about = s.words.text.trim().to_owned();
    if about.is_empty() {
        return;
    }
    let number = || RandomState::new().hash_one(Instant::now());
    let wanted = Wanted { id: format!("{:016x}{:016x}", number(), number()), about };
    base().act(move |store| store.want(&wanted));
    s.shut(tx);
}

/// Where everything that is picked goes.
fn goal(s: &State, look: &Look, record: &Record) -> El {
    let count = record.projects.len() + 1;
    let goals = record.projects.iter().enumerate().map(|(i, project)| {
        let (key, name) = (project.key.clone(), project.name.clone());
        let kind = look.project(project);
        line(s, look, format!("goal {key}"), (i, count))
            .description("Move it here")
            .child(icon(kind.icon, 24.0).color(kind.ink))
            .child(pair(title(look, &project.name), None))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.move_picked(format!("Moved to {name}"), tx, |place| place.project.clone_from(&key));
                s.shut(tx);
            })
    });
    let none = line(s, look, "goal none".into(), (count - 1, count))
        .child(icon(&icons::CLOSE, 24.0).color(look.soft))
        .child(pair(title(look, "No project"), None))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.move_picked("Taken out".into(), tx, |place| place.project = store::NOWHERE.into());
            s.shut(tx);
        });
    col().w_full().gap(2.0).px(12.0).children(goals).child(none)
}

/// What the last versions brought, day by day.
fn fresh(s: &State, look: &Look) -> El {
    let today = day_of(s.now);
    let mut news: Vec<_> = base().start.news.iter().collect();
    news.sort_by_key(|news| -news.code);
    let days = news.chunk_by(|a, b| day_of(a.code * 60) == day_of(b.code * 60)).map(|all| {
        let notes = all.iter().flat_map(|news| &news.notes).map(|note| {
            let dot = el().size(6.0, 6.0).mt(9.0).radius(3.0).fill(look.primary);
            row().w_full().gap(12.0).child(dot).child(text(note.clone()).font(look::BODY_LARGE).color(look.ink).grow(1.0).min_w(0.0))
        });
        let day = text(day_of(all[0].code * 60).near(today)).font(look::TITLE).color(look.ink).role("heading");
        col().w_full().gap(10.0).child(day).children(notes)
    });
    col().w_full().gap(24.0).px(24.0).children(days)
}

/// What is being changed: a project, or a computer.
struct Thing<'a> {
    key: &'a str,
    name: String,
    /// What it is called as long as the person gives it no name.
    plain: String,
    picture: &'static Icon,
    tint: Tint,
    project: Option<Arc<Project>>,
}

impl<'a> Thing<'a> {
    fn of(s: &State, look: &Look, record: &Record, key: &'a str) -> Option<Self> {
        if let Some(id) = key.strip_prefix("host:") {
            let host = record.hosts.iter().find(|host| host.id == id)?;
            let (picture, tint) = computers::face(s, look, record, id);
            return Some(Self { key, name: record.computer(id), plain: host.name.clone(), picture, tint, project: None });
        }
        let project = record.projects.iter().find(|project| project.key == key)?.clone();
        let kind = look.project(&project);
        Some(Self { key, name: project.name.clone(), plain: record.plain(&project), picture: kind.icon, tint: kind.tint, project: Some(project) })
    }

    /// Its icon on its own shape.
    fn face(&self, size: f32) -> El {
        let picture = icon(self.picture, size * 0.52).color(self.tint.on);
        match &self.project {
            Some(project) => on_shape(shapes::shape(Some(project.number)), self.tint.back, size, picture),
            None => el().size(size, size).center().radius(size / 3.0).fill(self.tint.back).motion(feel::FADE).child(picture),
        }
    }
}

fn choices(s: &State, look: &Look, record: &Record, thing: &Thing) -> El {
    let (key, name) = (thing.key.to_owned(), thing.name.clone());
    let mut acts = vec![
        act(s, look, "Rename", &icons::EDIT_NOTE, None, move |s, _| {
            s.words = TextEdit::new(&name);
            s.detail = Some(Detail::Name);
        }),
        act(s, look, "Icon and colour", &icons::PALETTE, Some(thing.face(30.0)), |s, _| s.detail = Some(Detail::Looks)),
    ];
    let Some(project) = &thing.project else { return bars(acts) };
    let (pinned, hidden) = (project.pinned, project.hidden);
    let (pin, hide) = (key.clone(), key.clone());
    let (words, picture) = if pinned { ("Unpin", &icons::KEEP_OFF) } else { ("Pin", &icons::KEEP) };
    acts.push(act(s, look, words, picture, None, move |s, tx| {
        s.edit(&pin, |label| label.pinned = !pinned);
        s.shut(tx);
    }));
    let (words, picture) = if hidden { ("Show in the list again", &icons::VISIBILITY) } else { ("Hide", &icons::VISIBILITY_OFF) };
    acts.push(act(s, look, words, picture, None, move |s, tx| {
        s.edit(&hide, |label| label.hidden = !hidden);
        s.shut(tx);
    }));
    let (joined, alike) = (record.joined(project), record.alike(project));
    if record.projects.len() < 2 && joined.is_empty() {
        return bars(acts);
    }
    let question = match (alike.is_empty(), joined.is_empty()) {
        (false, _) => "The same project?",
        (true, false) => "The same project",
        (true, true) => "Does it have another name?",
    };
    let mut same: Vec<Placed> = Vec::new();
    for old in joined {
        let (picture, name) = (icon(&icons::CHECK, 24.0).color(look.primary), record.name(&old));
        let undo = small(s, look, format!("undo {old}"), "Undo", Color::TRANSPARENT, look.primary);
        let undo = undo.on_press(move |s: &mut State, _: &mut Tx| s.edit(&old, |label| label.same.clear()));
        same.push(note(look, picture, &name, "Part of this project".into(), undo));
    }
    for other in alike {
        let kind = look.project(&other);
        let (time, places) = where_from(record, &other);
        let (from, to) = (other.key.clone(), key.clone());
        let join = small(s, look, format!("join {from}"), "Put together", look.pale, look.on_pale).on_press(move |s: &mut State, tx: &mut Tx| {
            s.edit(&from, |label| label.same.clone_from(&to));
            tx.haptic(Haptic::Selection);
        });
        same.push(note(look, icon(kind.icon, 24.0).color(kind.ink), &other.name, format!("{} on {places}", look::duration(time)), join));
    }
    let more = icon(&icons::CHEVRON_RIGHT, 20.0).color(look.soft);
    same.push(act(s, look, "Another project", &icons::ADD, Some(more), |s, _| s.detail = Some(Detail::Others)));
    col().w_full().child(bars(acts)).child(quiet(question, look).pl(20.0).pt(20.0).pb(8.0)).child(bars(same))
}

fn rename(s: &State, look: &Look, thing: &Thing) -> El {
    let save = |thing: &Thing| {
        let (key, plain, old) = (thing.key.to_owned(), thing.plain.clone(), thing.name.clone());
        move |s: &mut State, _: &mut Tx| {
            let name = s.words.text.trim().to_owned();
            if name != old {
                s.edit(&key, |label| label.name = if name == plain { String::new() } else { name.clone() });
            }
            s.detail = None;
        }
    };
    let able = s.words.text.trim() != thing.name;
    col()
        .w_full()
        .gap(12.0)
        .px(16.0)
        .child(field(s, look, &thing.plain, (1, 1), true).on_submit(save(thing)))
        .child(main(s, look, "save", "Save", None, able).on_press(save(thing)))
}

fn looks(s: &State, look: &Look, thing: &Thing) -> El {
    let dot = |i: usize| {
        let (name, key, tint) = (format!("color {i}"), thing.key.to_owned(), look.hue(i as i32));
        let (on, held) = (tint.back == thing.tint.back, s.touch.on(&name));
        let ring = el().size(38.0, 38.0).center().radius(19.0).border(2.0, if on { tint.line } else { tint.line.alpha(0.0) }).motion(feel::FADE);
        let size = if on { 26.0 } else { 34.0 };
        el().key(name.clone())
            .role("radio")
            .label(COLORS[i])
            .checked(on)
            .size(44.0, 44.0)
            .center()
            .radius(if held { 14.0 } else { 22.0 })
            .fill(if held { tint.back } else { tint.back.alpha(0.0) })
            .motion(MOVE_FAST)
            .touched(name)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.edit(&key, |label| label.color = i as i32);
                tx.haptic(Haptic::Selection);
            })
            .child(ring.child(el().size(size, size).radius(size / 2.0).fill(tint.line).motion(MOVE_FAST)))
    };
    let picture = |(name, picture): &(&'static str, &'static Icon)| {
        let (name, picture, key, id) = (*name, *picture, thing.key.to_owned(), format!("icon {name}"));
        let (on, held) = (std::ptr::eq(picture, thing.picture), s.touch.on(&id));
        el().key(id.clone())
            .role("radio")
            .label(look::capital(&name.replace('_', " ")))
            .checked(on)
            .size(44.0, 44.0)
            .center()
            .radius(if held || on { 14.0 } else { 22.0 })
            .fill(if on || held { thing.tint.back } else { thing.tint.back.alpha(0.0) })
            .motion(MOVE_FAST)
            .touched(id)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.edit(&key, |label| label.icon = name.into());
                tx.haptic(Haptic::Selection);
            })
            .child(icon(picture, 24.0).color(if on { thing.tint.on } else { look.ink }))
    };
    let dots = |from: usize| row().w_full().justify_between().children((from..from + 5).map(dot));
    col()
        .w_full()
        .px(20.0)
        .items_center()
        .child(thing.face(76.0).mt(4.0).mb(20.0))
        .child(dots(0))
        .child(dots(5).mt(4.0))
        .child(row().mt(16.0).w(320.0).flex_wrap().gaps(2.0, 2.0).children(icons::PROJECT.iter().map(picture)))
}

fn others(s: &State, look: &Look, record: &Record, project: &Arc<Project>) -> El {
    let others: Vec<_> = record.projects.iter().filter(|other| other.key != project.key).collect();
    let count = others.len();
    col().w_full().gap(2.0).px(12.0).children(others.into_iter().enumerate().map(|(i, other)| {
        let kind = look.project(other);
        let (from, to) = (other.key.clone(), project.key.clone());
        line(s, look, format!("other {from}"), (i, count))
            .child(icon(kind.icon, 24.0).color(kind.ink))
            .child(pair(title(look, &other.name), None))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.edit(&from, |label| label.same.clone_from(&to));
                s.detail = None;
                tx.haptic(Haptic::Selection);
            })
    }))
}

/// How much time a project took, and on which computers.
fn where_from(record: &Record, project: &Project) -> (i64, String) {
    let pieces = record.of(project);
    let mut places: Vec<String> = Vec::new();
    for entry in pieces.iter().flat_map(|piece| &piece.steps) {
        let name = record.computer(&entry.host);
        if !places.contains(&name) {
            places.push(name);
        }
    }
    (pieces.iter().map(|piece| piece.time).sum(), places.join(" and "))
}

fn title(look: &Look, words: &str) -> El {
    text(words.to_owned()).font(look::TITLE).color(look.ink)
}

/// One row of a list in a sheet.
fn line(s: &State, look: &Look, key: String, at: (usize, usize)) -> El {
    let held = s.touch.on(&key);
    bar(s, look, key, at).fill(if held { look.dent } else { look.card })
}

/// A row that is told its place among the others.
type Placed<'a> = Box<dyn FnOnce((usize, usize)) -> El + 'a>;

/// Something that can be done.
fn act<'a>(
    s: &'a State,
    look: &'a Look,
    words: &'static str,
    picture: &'static Icon,
    last: Option<El>,
    act: impl Fn(&mut State, &mut Tx) + 'static,
) -> Placed<'a> {
    Box::new(move |place| line(s, look, words.into(), place).child(icon(picture, 24.0).color(look.soft)).child(pair(title(look, words), None)).children(last).on_press(act))
}

/// Something to read, with something small to press at its end.
fn note(look: &Look, picture: El, words: &str, below: String, last: El) -> Placed<'static> {
    let (fill, below) = (look.fill, quiet(below, look));
    let words = pair(title(look, words), Some(below));
    Box::new(move |(i, count)| {
        let row = row().w_full().min_h(56.0).items_center().gap(14.0).py(10.0).pl(16.0).pr(12.0);
        row.corners(feel::part(i, count, 24.0)).fill(fill).child(picture).child(words).child(last)
    })
}

/// Rows that belong together.
fn bars(rows: Vec<Placed>) -> El {
    let count = rows.len();
    col().w_full().gap(2.0).px(12.0).children(rows.into_iter().enumerate().map(|(i, row)| row((i, count))))
}

fn small(s: &State, look: &Look, key: String, words: &'static str, fill: Color, ink: Color) -> El {
    let held = s.touch.on(&key);
    row()
        .key(key.clone())
        .role("button")
        .label(words)
        .min_h(44.0)
        .px(14.0)
        .center()
        .radius(if held { 12.0 } else { 22.0 })
        .fill(if held { look.dent } else { fill })
        .motion(MOVE_FAST)
        .touched(key)
        .child(text(words).font(look::LABEL_LARGE).color(ink).nowrap())
}

impl State {
    /// The sheet has moved, by itself or under the finger.
    fn slid(&mut self, at: ScrollPos, rest: f32, tx: &mut Tx) {
        let (now, before) = (at.offset[1], self.glide.up.get());
        let up = (now / rest.min(at.max[1]).max(1.0)).clamp(0.0, 1.0);
        self.glide.up.set(up);
        self.glide.back.snap(1.0 - 0.06 * up);
        // Its round corners stay out of the cut, and some room as well, because this may come a picture late.
        self.glide.over.snap([0.0, -(now.min(at.viewport[1]) - ROUND - 60.0).max(0.0)]);
        let deep = now > at.viewport[1] + 0.5;
        let turned = self.deep != deep;
        self.deep = deep;
        let held = matches!(at.source, ScrollSource::Direct);
        if !self.risen && up > 0.99 {
            self.risen = true;
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        } else if self.risen && held && (up > 0.5) != (before > 0.5) {
            tx.haptic(Haptic::Selection);
        }
        if up < 0.002 && before > up {
            self.sunk();
        } else if !turned {
            tx.live_only();
        }
    }

    /// Sends the sheet back down.
    pub fn shut(&mut self, tx: &mut Tx) {
        if self.glide.up.get() < 0.01 {
            self.sunk();
        } else {
            self.risen = true;
            tx.scroll_to_with(KEY, 0.0, 0.0, REST);
        }
    }

    /// The sheet has gone.
    fn sunk(&mut self) {
        self.keep();
        self.sheet = None;
        self.meeting = None;
        self.detail = None;
        self.risen = false;
        self.deep = false;
        self.glide.up.set(0.0);
        self.glide.over.snap([0.0; 2]);
        self.glide.back.snap(1.0);
    }

    /// Keeps the person's own words, if they are new.
    fn keep(&mut self) {
        self.typed = None;
        let said = self.words.text.trim().to_owned();
        if matches!(self.sheet, Some(Sheet::Words)) && self.record.as_ref().is_some_and(|record| record.wish.text != said) {
            base().act(move |store| store.set_wish(&said));
        }
    }

    /// Keeps them once nobody has typed for a while.
    pub fn listen(&mut self, tx: &mut Tx) {
        let Some(typed) = self.typed.filter(|_| matches!(self.sheet, Some(Sheet::Words))) else { return };
        match PAUSE.checked_sub(typed.elapsed()) {
            Some(left) if !left.is_zero() => tx.wake_after(left),
            _ => self.keep(),
        }
    }
}
