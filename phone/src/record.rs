//! What the entries of all computers say together: projects, pieces of work and days.

use crate::{
    icons,
    store::{All, Entry, Host, Label, NOWHERE, Place, Task, Told, Wanted, Wish, Work},
};
use chrono::{Local, NaiveDate, TimeZone};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    hash::Hash,
    sync::Arc,
};

/// The colours that projects can have. The last one is grey, which only a person gives.
pub const COLORS: i32 = 10;

/// A single recording that stays below this many seconds is a short thing.
const SHORT: i64 = 600;

/// What pieces of work add up to over the weeks. A computer gave it its name and its picture, and what the person changed goes on top.
/// Several computers can know the same one, each by an id of its own: the phone goes by the `key`.
/// The `number` is made from the key and gives a project its shape.
#[derive(Clone, PartialEq)]
pub struct Project {
    pub key: String,
    pub name: String,
    pub icon: String,
    pub about: String,
    pub category: String,
    pub number: i32,
    pub color: i32,
    pub pinned: bool,
    pub hidden: bool,
}

/// One move forward in a piece of work: the recordings of a day that were about the same thing, from the newest to the oldest.
pub struct Move {
    pub name: String,
    pub key: String,
    pub entries: Vec<Arc<Entry>>,
    pub start: i64,
    pub end: i64,
    pub time: i64,
}

/// Steps with the same goal, from the newest to the oldest. A step that belongs to nothing bigger is a piece of its own, and then nothing is `said` about it.
/// What one day has of a piece knows the whole one.
pub struct Piece {
    pub id: String,
    pub said: bool,
    pub name: String,
    pub project: Option<Arc<Project>>,
    pub steps: Vec<Arc<Entry>>,
    pub moves: Vec<Move>,
    pub start: i64,
    pub end: i64,
    pub time: i64,
    pub category: String,
    /// Where it stands, which only its last day knows.
    pub now: String,
    /// What this is called in the timeline, where every day has a part of its own.
    pub line: String,
    whole: Option<Arc<Piece>>,
}

/// One day: its pieces of work from the newest to the oldest, the `short` things between them, and how long the computers were `idle`.
pub struct Day {
    pub day: NaiveDate,
    pub pieces: Vec<Arc<Piece>>,
    pub short: Vec<Arc<Piece>>,
    pub idle: i64,
}

/// Everything the computers recorded, put together for the screens, from the newest to the oldest.
#[derive(Default)]
pub struct Record {
    pub hosts: Vec<Host>,
    pub wish: Wish,
    /// Everything that somebody did.
    pub steps: Vec<Arc<Entry>>,
    /// All pieces of work as a whole.
    pub pieces: Vec<Arc<Piece>>,
    pub days: Arc<[Day]>,
    /// All projects, the last one that something happened in first.
    pub projects: Vec<Arc<Project>>,
    /// Projects that the person asked for and that nothing belongs to yet, each with its name if it has one by now.
    pub asked: Vec<(Wanted, String)>,
    /// The colours of projects that had none yet. They are to be kept, so that a project never changes its colour by itself.
    pub painted: Vec<Label>,
    /// What was asked for in each conversation, from the first to the last, by its computer and its name.
    tasks: HashMap<String, Vec<Arc<Task>>>,
    /// What of it each step stands for, by the key of the step.
    ticked: HashMap<String, Vec<Arc<Task>>>,
    within: HashMap<String, Vec<Arc<Piece>>>,
    names: Names,
}

/// How what the computers know goes together with what the person said about it.
#[derive(Default)]
struct Names {
    works: HashMap<String, Work>,
    places: HashMap<String, Place>,
    /// The id that stands for each id and for each name. Computers that gave a project the same name mean the same one.
    keys: HashMap<String, String>,
    /// What the computers say about each project, by its key.
    said: HashMap<String, Vec<Told>>,
    /// What the person said about each project, by its key.
    labels: HashMap<String, Label>,
    /// All pieces of work and the steps that can stand for one.
    there: HashSet<String>,
}

impl Piece {
    fn new(id: String, said: Option<&Work>, project: Option<Arc<Project>>, steps: Vec<Arc<Entry>>, whole: Option<Arc<Piece>>) -> Self {
        let start = steps.last().map_or(0, |e| e.start);
        let end = latest(&steps);
        let moves = grouped(steps.iter().cloned(), |e| if e.step.is_empty() { e.key() } else { format!("{} {}", day_of(e.start), e.step) });
        let now = match said {
            _ if steps.len() == 1 => steps[0].summary.clone(),
            Some(work) if whole.as_ref().is_none_or(|w| w.end == end) => work.now.clone(),
            _ => String::new(),
        };
        Piece {
            line: if said.is_some() { format!("{id} {}", day_of(start)) } else { id.clone() },
            said: said.is_some(),
            name: said.map_or_else(|| steps[0].title.clone(), |work| work.name.clone()),
            moves: moves.into_iter().map(|(_, all)| Move::new(all)).collect(),
            time: spent(&steps),
            category: most(steps.iter().map(|e| &e.category)).cloned().unwrap_or_default(),
            id,
            project,
            steps,
            start,
            end,
            now,
            whole,
        }
    }

    /// The piece with all its days.
    pub fn whole(&self) -> &Piece {
        self.whole.as_deref().unwrap_or(self)
    }

    /// A single recording says everything itself. A list with one step would only repeat it.
    pub fn single(&self) -> bool {
        self.steps.len() == 1
    }
}

impl Move {
    fn new(entries: Vec<Arc<Entry>>) -> Self {
        let last = &entries[entries.len() - 1];
        Move {
            name: if entries[0].step.is_empty() { entries[0].title.clone() } else { entries[0].step.clone() },
            key: last.key(),
            start: last.start,
            end: latest(&entries),
            time: spent(&entries),
            entries,
        }
    }
}

impl Names {
    fn key(&self, name: &str) -> String {
        self.keys.get(name).or_else(|| self.keys.get(&name.to_lowercase())).map_or(name, |key| key).to_owned()
    }

    /// A piece of work that the person put together with another one goes by that one, as long as there is such a one.
    fn piece(&self, step: &Entry) -> String {
        let mut id = if self.works.contains_key(&step.work) { step.work.clone() } else { step.key() };
        let mut seen = HashSet::new();
        while let Some(place) = self.places.get(&id) {
            if place.same.is_empty() || seen.contains(&place.same) || !self.there.contains(&place.same) {
                break;
            }
            seen.insert(std::mem::replace(&mut id, place.same.clone()));
        }
        id
    }

    /// Where the computers filed a step.
    fn filed(&self, step: &Entry) -> String {
        self.key(self.works.get(&self.piece(step)).map_or(&step.project, |work| &work.project))
    }

    /// A project that the person put together with another one goes by that one.
    fn lead(&self, key: String) -> String {
        let (mut key, mut seen) = (key, HashSet::new());
        while let Some(label) = self.labels.get(&key).filter(|label| !label.same.is_empty()) {
            let next = self.key(&label.same);
            if next == key || seen.contains(&next) {
                break;
            }
            seen.insert(std::mem::replace(&mut key, next));
        }
        key
    }

    /// The project of a step: where the person put it, or else where the computers did.
    fn project(&self, step: &Entry) -> String {
        match self.places.get(&self.piece(step)).map_or("", |place| &place.project) {
            NOWHERE => String::new(),
            "" => {
                let filed = self.filed(step);
                if filed.is_empty() { filed } else { self.lead(filed) }
            }
            put => self.lead(self.key(put)),
        }
    }

    fn label(&self, key: &str, change: impl Fn(&mut Label)) -> Vec<Label> {
        let mut ids: Vec<&str> = Vec::new();
        for id in self.said.get(key).into_iter().flatten().map(|told| told.id.as_str()).chain([key]) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let known = self.labels.get(key);
        let label = |id: &str| {
            let mut label = known.cloned().unwrap_or_else(|| Label::new(id));
            label.project = id.to_owned();
            change(&mut label);
            label
        };
        ids.into_iter().map(label).collect()
    }
}

impl Record {
    pub fn new(all: All, hosts: Vec<Host>, wish: Wish) -> Self {
        let entries = once(all.entries.into_iter().map(Arc::new).collect());
        let steps: Vec<_> = entries.iter().filter(|e| e.category != "Idle").cloned().collect();
        let names = names(&steps, all.works, &all.told, all.labels, all.places);

        let groups: Vec<_> = grouped(steps.iter().cloned(), |step| names.project(step)).into_iter().filter(|(key, _)| !key.is_empty()).collect();
        let mut colors: Vec<_> = groups.iter().map(|(key, _)| names.labels.get(key).map_or(-1, |label| label.color)).collect();
        let mut painted = Vec::new();
        for i in 0..colors.len() {
            if colors[i] < 0 {
                // The one that stands farthest away in the list.
                let near = |color: &i32| colors.iter().enumerate().filter(|(_, c)| *c == color).map(|(at, _)| at.abs_diff(i)).min().unwrap_or(usize::MAX);
                let color = first_max(0..COLORS - 1, near).unwrap_or_default();
                colors[i] = color;
                painted.extend(names.label(&groups[i].0, |label| label.color = color));
            }
        }
        let projects: HashMap<_, _> = groups.iter().zip(&colors).map(|((key, steps), color)| (key.clone(), Arc::new(project(&names, key, steps, *color)))).collect();

        let group = |steps: Vec<Arc<Entry>>, whole: &HashMap<String, Arc<Piece>>| {
            let mut pieces: Vec<_> = grouped(steps, |step| names.piece(step))
                .into_iter()
                .map(|(id, steps)| {
                    let project = projects.get(&names.project(&steps[0])).cloned();
                    let (said, whole) = (names.works.get(&id), whole.get(&id).cloned());
                    Arc::new(Piece::new(id, said, project, steps, whole))
                })
                .collect();
            pieces.sort_by_key(|piece| Reverse(piece.end));
            pieces
        };
        let pieces = group(steps.clone(), &HashMap::new());
        let whole = pieces.iter().map(|piece| (piece.id.clone(), piece.clone())).collect();
        let days = grouped(entries, |e| day_of(e.start))
            .into_iter()
            .map(|(day, all)| {
                let (idle, real): (Vec<_>, Vec<_>) = all.into_iter().partition(|e| e.category == "Idle");
                let (pieces, short) = part(group(real, &whole));
                Day { day, pieces, short, idle: spent(&idle) }
            })
            .collect();

        let within: HashMap<_, _> =
            grouped(pieces.iter().filter(|piece| piece.project.is_some()).cloned(), |piece| piece.project.as_ref().map_or(String::new(), |project| project.key.clone()))
                .into_iter()
                .collect();
        let mut recent: Vec<_> = groups.iter().filter_map(|(key, _)| projects.get(key).cloned()).collect();
        recent.sort_by_key(|project| Reverse(within.get(&project.key).and_then(|pieces| pieces.first()).map_or(0, |piece| piece.end)));
        let asked = all
            .wanted
            .into_iter()
            .filter(|wanted| !projects.contains_key(&names.lead(names.key(&wanted.id))))
            .map(|wanted| {
                let name = all.told.iter().find(|told| told.id == wanted.id).map_or(String::new(), |told| told.name.clone());
                (wanted, name)
            })
            .collect();
        let (tasks, ticked) = tasks(all.tasks, &steps);
        Record { hosts, wish, steps, pieces, days, projects: recent, asked, painted, tasks, ticked, within, names }
    }

    /// What was asked for in a conversation.
    pub fn tasks(&self, host: &str, chat: &str) -> &[Arc<Task>] {
        self.tasks.get(&format!("{host}{chat}")).map_or(&[], |tasks| tasks)
    }

    /// What got done in the time of a step, and what was asked for in it and still waits.
    pub fn ticked(&self, step: &Entry) -> &[Arc<Task>] {
        if self.ticked.is_empty() { &[] } else { self.ticked.get(&step.key()).map_or(&[], |tasks| tasks) }
    }

    /// What still waits to be done for a project, the newest first, each with the step it was asked for in.
    pub fn waiting(&self, project: &Project) -> Vec<(Arc<Task>, Arc<Entry>)> {
        let steps = self.of(project).iter().flat_map(|piece| &piece.steps);
        let open = |step: &Arc<Entry>| self.ticked(step).iter().filter(|task| task.open()).map(|task| (task.clone(), step.clone())).collect::<Vec<_>>();
        let mut all: Vec<_> = steps.flat_map(open).collect();
        all.sort_by_key(|(task, _)| Reverse(task.asked));
        all
    }

    /// The pieces of work of a project.
    pub fn of(&self, project: &Project) -> &[Arc<Piece>] {
        self.within.get(&project.key).map_or(&[], |pieces| pieces)
    }

    /// A project by any of its ids and names.
    pub fn project(&self, name: &str) -> Option<&Arc<Project>> {
        let key = self.names.lead(self.names.key(name));
        self.projects.iter().find(|project| project.key == key)
    }

    /// What a project is called, also one that the person put together with another.
    pub fn name(&self, key: &str) -> String {
        let label = self.names.labels.get(key).map(|label| &label.name).filter(|name| !name.is_empty());
        label.or_else(|| self.names.said.get(key).map(|said| &said[0].name)).map_or(key, |name| name).to_owned()
    }

    /// What the computers call a project.
    pub fn plain(&self, project: &Project) -> String {
        self.names.said.get(&project.key).map_or(&project.key, |said| &said[0].name).to_owned()
    }

    /// What the person says about a project after this `change`, once for each id that the computers know it by.
    pub fn label(&self, key: &str, change: impl Fn(&mut Label)) -> Vec<Label> {
        self.names.label(key, change)
    }

    /// The name of a computer: the one it was given here, or its own.
    pub fn computer(&self, id: &str) -> String {
        let given = self.host(id).name;
        let own = || self.hosts.iter().find(|host| host.id == id).map(|host| host.name.clone()).unwrap_or_default();
        if given.is_empty() { own() } else { given }
    }

    /// What the person said about a computer, which goes by its id with a word before it.
    pub fn host(&self, id: &str) -> Label {
        let key = format!("host:{id}");
        self.names.labels.get(&key).cloned().unwrap_or_else(|| Label::new(&key))
    }

    /// Where the person put a piece of work.
    pub fn place(&self, work: &str) -> Place {
        self.names.places.get(work).cloned().unwrap_or_else(|| Place { work: work.to_owned(), project: String::new(), same: String::new() })
    }

    /// The keys of the projects that the person put together with this one.
    pub fn joined(&self, project: &Project) -> Vec<String> {
        let mut keys: Vec<_> = self.names.labels.keys().filter(|key| **key != project.key && self.names.lead((*key).clone()) == project.key).cloned().collect();
        keys.sort_by_key(|key| self.name(key));
        keys
    }

    /// Projects whose names look like that of this one.
    pub fn alike(&self, project: &Project) -> Vec<Arc<Project>> {
        let plain = |name: &str| name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let mine = plain(&project.name);
        let like = |other: &str| other.chars().count().min(mine.chars().count()) >= 4 && (mine.contains(other) || other.contains(&mine));
        self.projects.iter().filter(|other| other.key != project.key && like(&plain(&other.name))).cloned().collect()
    }

    /// The piece of work that is going on at a `time`.
    pub fn current(&self, time: i64) -> Option<&Arc<Piece>> {
        self.pieces.iter().find(|piece| piece.said).filter(|piece| piece.end > time - 45 * 60)
    }

    pub fn piece(&self, id: &str) -> Option<&Arc<Piece>> {
        self.pieces.iter().find(|piece| piece.id == id)
    }
}

fn names(steps: &[Arc<Entry>], works: Vec<Work>, told: &[Told], labels: Vec<Label>, places: Vec<Place>) -> Names {
    // The computer with most of its steps says what a piece of work is, and the one with the newest step knows where it stands.
    let mut count: HashMap<(&str, &str), usize> = HashMap::new();
    let mut last: HashMap<&str, &str> = HashMap::new();
    for step in steps {
        *count.entry((&step.work, &step.host)).or_default() += 1;
        last.entry(&step.work).or_insert(&step.host);
    }
    let works = grouped(works, |work| work.id.clone()).into_iter().filter_map(|(id, all)| {
        let newest = all.iter().find(|work| last.get(id.as_str()) == Some(&work.host.as_str())).unwrap_or(&all[0]).now.clone();
        let best = first_max(all, |work| count.get(&(id.as_str(), work.host.as_str())).copied().unwrap_or(0))?;
        Some((id, Work { now: newest, ..best }))
    });
    let mut names = Names { works: works.collect(), places: places.into_iter().map(|place| (place.work.clone(), place)).collect(), ..Names::default() };
    if names.places.values().any(|place| !place.same.is_empty()) {
        names.there = names.works.keys().cloned().chain(steps.iter().map(|step| step.key())).collect();
    }

    let named = || told.iter().filter(|told| !told.name.is_empty()).cloned();
    for (name, all) in grouped(named(), |told| told.name.to_lowercase()) {
        let key = all.iter().map(|told| &told.id).min().cloned().unwrap_or_default();
        names.keys.extend(all.into_iter().map(|told| told.id).chain([name]).map(|id| (id, key.clone())));
    }
    names.said = grouped(named(), |told| names.key(&told.id)).into_iter().collect();

    // Before projects had ids, they went by the names of folders.
    let folders: HashMap<_, _> = grouped(steps.iter().filter(|step| !step.project.is_empty()), |step| step.project.clone())
        .into_iter()
        .map(|(folder, steps)| (folder, most(steps.into_iter().map(|step| names.filed(step))).unwrap_or_default()))
        .collect();
    let (known, plain): (Vec<_>, Vec<_>) = labels.into_iter().partition(|label| names.keys.contains_key(&label.project));
    names.labels = plain
        .into_iter()
        .chain(known)
        .map(|label| {
            let key = names.key(&label.project);
            let key = if key != label.project || names.keys.contains_key(&key) { key } else { folders.get(&label.project).filter(|key| !key.is_empty()).cloned().unwrap_or(key) };
            (key, label)
        })
        .collect();
    names
}

fn project(names: &Names, key: &str, steps: &[Arc<Entry>], color: i32) -> Project {
    let label = names.labels.get(key);
    let given = |of: fn(&Label) -> &String| label.map(of).filter(|text| !text.is_empty()).cloned();
    // The computer where most of it happened says what it is.
    let from = |host: &str| steps.iter().filter(|step| step.host == host).count();
    let best = names.said.get(key).and_then(|said| first_max(said, |told| from(&told.host)));
    // A computer with an older version of Strata has pictures for pieces of work instead.
    let old = || most(steps.iter().rev().filter_map(|step| names.works.get(&step.work)).map(|work| work.icon.clone()).filter(|icon| icons::project(icon).is_some()));
    Project {
        key: key.to_owned(),
        name: given(|label| &label.name).or_else(|| best.map(|told| told.name.clone())).unwrap_or_else(|| key.to_owned()),
        icon: given(|label| &label.icon).or_else(|| best.map(|told| told.icon.clone())).or_else(old).unwrap_or_default(),
        about: best.map(|told| told.about.clone()).unwrap_or_default(),
        category: most(steps.iter().map(|step| &step.category)).cloned().unwrap_or_default(),
        number: number(key),
        color,
        pinned: label.is_some_and(|label| label.pinned),
        hidden: label.is_some_and(|label| label.hidden),
    }
}

/// The number that a word has always had on the phone, so that every project keeps its shape.
fn number(word: &str) -> i32 {
    word.encode_utf16().fold(0i32, |sum, unit| sum.wrapping_mul(31).wrapping_add(i32::from(unit))) & i32::MAX
}

/// Two computers can know the same recording, as when both have read a conversation. It counts once, as the computer has it that knows more of that day.
fn once(all: Vec<Arc<Entry>>) -> Vec<Arc<Entry>> {
    let mut times: HashMap<&str, usize> = HashMap::new();
    for e in &all {
        *times.entry(&e.id).or_default() += 1;
    }
    if times.values().all(|times| *times == 1) {
        return all;
    }
    let mut count: HashMap<(NaiveDate, &str), usize> = HashMap::new();
    for e in &all {
        *count.entry((day_of(e.start), &e.host)).or_default() += 1;
    }
    let much = |e: &Arc<Entry>| (count.get(&(day_of(e.start), e.host.as_str())).copied(), e.host.clone());
    let mut best: HashMap<&str, &Arc<Entry>> = HashMap::new();
    for e in all.iter().filter(|e| times[e.id.as_str()] > 1) {
        best.entry(&e.id).and_modify(|one| if much(e) > much(one) { *one = e }).or_insert(e);
    }
    all.iter().filter(|e| best.get(e.id.as_str()).is_none_or(|one| Arc::ptr_eq(one, e))).cloned().collect()
}

/// What gets a row of its own, and the short things, which share one unless there is only one.
pub fn part(pieces: Vec<Arc<Piece>>) -> (Vec<Arc<Piece>>, Vec<Arc<Piece>>) {
    let short = |piece: &Arc<Piece>| piece.time < SHORT && piece.whole().steps.len() == 1;
    if pieces.iter().filter(|piece| short(piece)).count() > 1 {
        let (short, long) = pieces.into_iter().partition(short);
        (long, short)
    } else {
        (pieces, Vec::new())
    }
}

/// A day starts at four in the morning.
pub fn day_of(time: i64) -> NaiveDate {
    Local.timestamp_opt(time - 4 * 3600, 0).single().map(|time| time.date_naive()).unwrap_or_default()
}

pub fn begin(day: NaiveDate) -> i64 {
    let four = day.and_hms_opt(4, 0, 0).unwrap_or_default();
    Local.from_local_datetime(&four).earliest().map_or_else(|| four.and_utc().timestamp(), |time| time.timestamp())
}

/// How long some entries took together. What two of them share counts once.
pub fn spent(entries: &[Arc<Entry>]) -> i64 {
    let mut spans: Vec<_> = entries.iter().map(|e| (e.start, e.end)).collect();
    spans.sort_unstable();
    let mut until = 0;
    spans
        .into_iter()
        .map(|(start, end)| {
            let time = (end - start.max(until)).max(0);
            until = until.max(end);
            time
        })
        .sum()
}

fn latest(entries: &[Arc<Entry>]) -> i64 {
    entries.iter().map(|e| e.end).max().unwrap_or(0)
}

/// Groups that stay in the order in which they first come up.
fn tasks(all: Vec<Task>, steps: &[Arc<Entry>]) -> (HashMap<String, Vec<Arc<Task>>>, HashMap<String, Vec<Arc<Task>>>) {
    let tasks: HashMap<_, _> = grouped(all.into_iter().map(Arc::new), |task| format!("{}{}", task.host, task.chat())).into_iter().collect();
    let mut ticked: HashMap<String, Vec<Arc<Task>>> = HashMap::new();
    if tasks.is_empty() {
        return (tasks, ticked);
    }
    let name = |step: &Arc<Entry>| crate::chat::of(step).map_or(String::new(), |chat| format!("{}{chat}", step.host));
    for (chat, steps) in grouped(steps.iter().cloned(), name) {
        for task in tasks.get(&chat).into_iter().flatten().filter(|task| task.done() || task.open()) {
            // Steps go from the newest to the oldest.
            let time = if task.done() { task.at } else { task.asked };
            if let Some(step) = steps.iter().find(|step| step.start <= time).or(steps.last()) {
                ticked.entry(step.key()).or_default().push(task.clone());
            }
        }
    }
    (tasks, ticked)
}

fn grouped<T, K: Eq + Hash + Clone>(all: impl IntoIterator<Item = T>, key: impl Fn(&T) -> K) -> Vec<(K, Vec<T>)> {
    let mut places: HashMap<K, usize> = HashMap::new();
    let mut groups: Vec<(K, Vec<T>)> = Vec::new();
    for one in all {
        let key = key(&one);
        let at = *places.entry(key.clone()).or_insert(groups.len());
        if at == groups.len() {
            groups.push((key, Vec::new()));
        }
        groups[at].1.push(one);
    }
    groups
}

/// The first of the greatest ones.
fn first_max<T, K: Ord>(all: impl IntoIterator<Item = T>, key: impl Fn(&T) -> K) -> Option<T> {
    let mut best: Option<(K, T)> = None;
    for one in all {
        let key = key(&one);
        if best.as_ref().is_none_or(|(most, _)| key > *most) {
            best = Some((key, one));
        }
    }
    best.map(|(_, one)| one)
}

/// What is there most often.
fn most<T: Eq + Hash + Clone>(all: impl IntoIterator<Item = T>) -> Option<T> {
    first_max(grouped(all, T::clone), |(_, all)| all.len()).map(|(one, _)| one)
}
