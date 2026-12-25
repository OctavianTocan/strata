//! Order in the timeline, from close up to far away: entries form steps, steps form pieces of work, and those form projects.
//!
//! What belongs together only shows from a distance, so Luna reads a whole day at once. The day that is going on is read
//! again while entries come in, and any other day when something in it changed. Once a day it also looks at everything from
//! far away, to see which projects there are.
use crate::{chatgpt, model, store::{Entry, Project, Store, Work, now}};
use anyhow::Result;
use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone};
use serde_json::Value;
use std::{cmp::Reverse, collections::HashMap, fmt::Write, sync::Arc, time::Duration};

/// The phone has a picture for each of these.
const ICONS: &[&str] = &[
    "code", "terminal", "bug", "phone", "computer", "server", "database", "cloud", "web", "chip", "key", "lock", "shield", "design", "brush",
    "picture", "camera", "video", "tv", "music", "microphone", "headphones", "game", "puzzle", "writing", "book", "notes", "course",
    "language", "search", "science", "math", "chart", "list", "calendar", "clock", "chat", "mail", "call", "people", "person", "handshake",
    "briefcase", "office", "law", "shop", "cart", "money", "bank", "receipt", "box", "delivery", "home", "furniture", "plant", "pet",
    "child", "health", "medicine", "sport", "running", "bike", "car", "train", "travel", "map", "food", "cooking", "coffee", "party",
    "gift", "tool", "energy", "weather", "star", "flag", "rocket", "idea", "link", "layers",
];

const LEVELS: &str = "\
A project is something the person keeps coming back to, with no end in sight: a product, a client, a course, a garden, looking for a job, practising for something.
A piece of work is one thing inside a project that gets finished and could be ticked off: one feature, one exercise, one application, one article, one trip. Whatever could be ticked off by itself is a piece of work of its own: ten exercises are ten pieces of work in one project, and so are applications to two companies. It can take ten minutes or three weeks, across apps, conversations and pauses of days.
A step is one move forward in a piece of work. It is made of one recording, or of several that were about the same move.";

const DAY: &str = "\
You read one day of a person's timeline and sort it, so that they see at a glance what they did and what it was part of. The numbered lines are recordings of a few minutes each. Every recording belongs to a step, every step to a piece of work, and most pieces of work to a project.
{LEVELS}
First write in \"mostly\", for every recording by itself, its number and in two to six words what most of its time went into, as its title says it. That decides where it belongs. What it only mentions beside that, such as a glance at another window, a message or a list, decides nothing: \"Baked the bread\" never belongs to a kitchen plan because the plan was open for a minute, and recordings that share only such a side note are no piece of work.
Look at the whole day before you decide. For each piece of work, first say in \"goal\" what the person has once it is finished, in one short sentence. Recordings that work towards that goal belong to it, also when one was planning, one was doing and one was checking, in other apps or hours apart. Sharing a project, an app, a kind of activity or the hour is not enough, and one conversation (the letter after the app) can turn from one piece of work to another. If the goal needs an \"and\", it is two pieces of work.
Known pieces of work come first, each with a W number. When the day goes on with one of them, also after weeks, put its number in \"is\" and keep its name and project. Leave \"is\" empty for everything else: the same kind of thing is not the same thing. A recording with a W number behind it was put there earlier. Leave it there, in the step named behind the number, unless it is about something else. When two known ones turn out to be the same thing, put everything under the earlier one.
The project follows from the goal and not from where the recording was made. The word in [ ] is only a folder or a guess: an exercise that was solved in the folder of a product is practice, and no work on that product. Take a project from the list when the goal is part of it, but never one that is only similar. Otherwise name a new one: the product, website, tool, client or company that the work was for, the site or course an exercise is from, or what the person is preparing for. A project has the name they would say to a friend, never the name of a folder or of a kind of activity. Leave \"project\" empty only for what stands for itself, such as the news, a film, a chat with a friend or an errand.
Names are read from the outside in, project, piece of work, step, and each one adds only what the names before it leave open. Garden: Raised beds: Measured the plot, Ordered the wood, Filled them with soil. Webshop: Faster checkout: Found the slow pages, Shrank the pictures, Compared before and after. A piece of work is named after the thing itself, in one to five words, as it would stand on a list of things to do: \"Faster checkout\" and not \"Checkout review\", \"Checkout setup\" or \"Webshop checkout\". Before the steps, write in \"said\" every word that the project, the piece of work and the goal already used. The steps use none of these words, not even in another form: they say what else there is to say. A step has two to six words on what changed or was found out, beginning with a verb in the past tense, and no two steps say the same: where they would, they are one step. \"now\" is one short sentence on where the piece of work stood at the end of the day, empty when there is only one recording.
Leave out recordings in which nothing happened, such as a pause or an empty window.
";

const DAY_ANSWER: &str = "\
Answer only with JSON: {\"mostly\":[\"1: \"],\"work\":[{\"is\":\"\",\"goal\":\"\",\"project\":\"\",\"name\":\"\",\"now\":\"\",\"said\":\"\",\"steps\":[{\"name\":\"\",\"of\":[1,2]}]}],\"projects\":[{\"name\":\"\",\"icon\":\"\",\"about\":\"\"}]}. The number of every recording appears exactly once. \
\"projects\" describes every project you named that was not on the list.";

const FAR: &str = "\
You look at everything a person has worked on, from far away, and say which projects they have.
{LEVELS}
The first numbered lines are the projects so far, some of them no more than the name of a folder, followed by some of the things in them. Look at the things, not only at the name. Lines that stand for the same project become one: a product before and after it got its final name, a folder and what is in it, an abbreviation. A line that stands for one piece of work joins the project it is a part of. Looking for a job is one project, with every application and interview in it: a company the person only applied to is no project of its own. Things the person would tell apart when asked what they are busy with stay apart. A name that says nothing, such as a program that was only open or a folder with a bit of everything, is no project: leave it out.
The other numbered lines are single pieces of work, with their folder in [ ]. Put each one into the project it is a part of. Two or more that are part of the same thing, which the person came back to on other days, are a new project. One alone is none. Leave out what stands for itself, such as the news, films, errands and chats: a person is no project.
Whatever the person asked for is a project in any case. Put everything into it that belongs there.
Name a project the way the person would say it: the name of the product, the site, the course or the company where there is one, never a kind of activity such as \"Coding\". Keep a name that already is that. Every project with \"no icon\" behind its name is in the answer too, alone if nothing joins it, and gets an icon that no other one has.";

const FAR_ANSWER: &str = "\
Answer only with JSON: {\"projects\":[{\"of\":[1,4],\"name\":\"\",\"icon\":\"\",\"about\":\"\"}]}. A number appears at most once.";

/// How a project is described, by both looks.
fn pictures() -> String {
    format!(
        "{NAMES} \"icon\" is the word from this list that shows best what the project is about, for example what its product is for. That something \
        is code, an app or a website says nothing, because most things are. No two projects have the same icon as long as another one fits: {}.",
        ICONS.join(", "))
}

/// How a project is called, by every look.
const NAMES: &str = "\
A project has its everyday name of one to three words, the way the person would write it on a list of what they are busy with: with a capital letter at \
the beginning and spaces between the words. It is never the name of a folder, only what that stands for: \"garden-planner-v2\" is \"Garden planner\", \
\"thesis_final\" is \"Thesis\", \"pdf-tools\" is \"PDF tools\". A product, a site, a course or a company is written the way it writes itself. \"about\" says in up to twelve plain \
words what the project is, like the line below the name of an app in a store: \"An app that plans a vegetable garden over the year\", \"The search for \
a flat closer to work\". It is one thought and never a list, neither of parts nor of what was done, and it leaves out the name of the \
project and of folders.";

/// Which version of the rules above the names follow. With a higher number every project is looked at once more.
const RULES: i64 = 2;

const NAME: &str = "\
You give a person's projects the names and descriptions they would choose themselves.
{NAMES}
A name that already is like that stays exactly as it is. Every other one gets better: look at the folders in [ ] and at what is in the project to \
understand what it is. A project that is also on another computer has the same name there. No two projects have the same name.
Answer only with JSON: {\"projects\":[{\"number\":1,\"name\":\"\",\"about\":\"\"}]}, with every project of the list in it.";

/// A day is read again at most this often.
const AGAIN: i64 = 15 * 60;
/// Pieces of work this close are always at hand. Older ones only when they sound like the day.
const WEEK: i64 = 7 * 86400;

pub async fn watch(store: Arc<Store>) -> Result<()> {
    loop {
        let more = look(&store).await;
        model::report(&store, "pieces of work", &more);
        let wait = match more {
            Err(_) => 900,
            Ok(true) => 1,
            Ok(false) => 30,
        };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

/// Takes the next look that is due, if there is one.
pub async fn look(store: &Store) -> Result<bool> {
    let known: Vec<Project> = store.projects()?.into_iter().filter(|p| !p.name.is_empty()).collect();
    if !known.is_empty() && store.looks()?.get(&-1).is_none_or(|l| l.0 < RULES) {
        name(store, &known).await?;
        return Ok(true);
    }
    let far = store.looks()?.get(&0).map_or(0, |l| l.1);
    let asked = store.projects()?.iter().any(|p| p.name.is_empty() && p.at >= far);
    if let Some(day) = next(store)?.filter(|_| !asked) {
        gather(store, day).await?;
    } else if asked || day(far).0 < day(now()).0 && !store.starts()?.is_empty() {
        sort(store).await?;
    } else {
        return Ok(false);
    }
    Ok(true)
}

/// The day an entry belongs to, from four in the morning to four in the morning, like on the phone.
fn day(time: i64) -> (i64, i64) {
    let four = |day: NaiveDate| {
        let time = day.and_time(NaiveTime::from_hms_opt(4, 0, 0).unwrap());
        Local.from_local_datetime(&time).earliest().map_or(time.and_utc().timestamp(), |t| t.timestamp())
    };
    let date = (local(time).naive_local() - TimeDelta::hours(4)).date();
    (four(date), four(date + Days::new(1)))
}

fn local(time: i64) -> DateTime<Local> {
    DateTime::from_timestamp(time, 0).unwrap_or_default().with_timezone(&Local)
}

/// The next day to read: first the one going on, then the others in the order they happened, so that later ones can go on with
/// what earlier ones began.
fn next(store: &Store) -> Result<Option<(i64, i64)>> {
    let mut days: HashMap<(i64, i64), i64> = HashMap::new();
    for (start, seq) in store.starts()? {
        let last = days.entry(day(start)).or_default();
        *last = seq.max(*last);
    }
    let looks = store.looks()?;
    let changed = days.into_iter().filter(|(day, last)| {
        looks.get(&day.0).is_none_or(|(seen, at)| last > seen && now() - at >= AGAIN)
    });
    Ok(changed.map(|(day, _)| day).min_by_key(|day| (now() >= day.1, day.0)))
}

/// Gives projects better names and descriptions, once for every version of the rules. What a person changed about one on the phone stays anyway.
async fn name(store: &Store, known: &[Project]) -> Result<()> {
    let (folders, filed, elsewhere) = (store.folders()?, store.filed()?, elsewhere(store)?);
    let mut named: Vec<Project> = known.iter().map(|p| Project { name: proper(p.name.clone()), ..p.clone() }).collect();
    for some in known.chunks(40) {
        let mut text = String::new();
        for p in &elsewhere {
            let _ = writeln!(text, "On another computer: {}: {}", p.name, p.about);
        }
        text += "Projects:\n";
        for (i, p) in some.iter().enumerate() {
            let inside: Vec<&str> = filed.iter().filter(|(project, _)| *project == p.id).map(|(_, name)| name.as_str()).collect();
            let inside: Vec<&str> = (0..inside.len().min(12)).map(|n| inside[n * inside.len() / inside.len().min(12)]).collect();
            let _ = writeln!(text, "{}. {}{}: {} Such as {}", i + 1, p.name, listed(&folders, &p.id), p.about, inside.join("; "));
        }
        let answer = model::ask(store, &NAME.replace("{NAMES}", NAMES), &text, &[]).await?;
        for v in answer["projects"].as_array().into_iter().flatten() {
            let old = v["number"].as_u64().and_then(|n| some.get((n as usize).checked_sub(1)?));
            let Some(new) = old.and_then(|old| told(v, Some(old.clone()))) else { continue };
            // Luna only names again what has the name of a folder. The others are known by theirs.
            let stays = !bare(&old.unwrap().name, folders.get(&new.id)) || named.iter().any(|p| p.id != new.id && same(&p.name, &new.name));
            if let Some(p) = named.iter_mut().find(|p| p.id == new.id) {
                *p = if stays { Project { name: p.name.clone(), ..new } } else { new };
            }
        }
    }
    store.name(&named, RULES)
}

/// Whether a name is only that of a folder.
fn bare(name: &str, folders: Option<&Vec<String>>) -> bool {
    let plain = |name: &str| name.to_lowercase().replace(['-', '_'], " ");
    !name.chars().any(char::is_uppercase) || folders.is_some_and(|some| some.iter().any(|folder| plain(folder) == plain(name)))
}

/// The folders of a project as they stand in a question.
fn listed(folders: &HashMap<String, Vec<String>>, project: &str) -> String {
    let some = folders.get(project).map(|f| f.iter().take(6).map(String::as_str).collect::<Vec<_>>().join(", "));
    some.map_or(String::new(), |some| format!(" [{some}]"))
}

/// Says which projects there are.
async fn sort(store: &Store) -> Result<()> {
    let known = store.projects()?;
    // What is in each of them, oldest first.
    let mut files: Vec<Vec<String>> = vec![Vec::new(); known.len()];
    for (project, name) in store.filed()? {
        if let Some(i) = known.iter().position(|p| p.id == project) {
            files[i].push(name);
        }
    }
    let mut loose = store.loose()?;
    let asked: Vec<Entry> = known.iter().filter(|p| p.name.is_empty()).map(|p| Entry { title: p.about.clone(), ..Entry::default() }).collect();
    for w in store.alike(&asked, i64::MAX)?.into_iter().take(40) {
        if let Some(p) = known.iter().find(|p| p.id == w.project) {
            loose.push((w.id, format!("{} (now part of {}): {}", w.name, p.name, w.now), w.seq));
        }
    }
    // Something finds its place while it is new or has just changed. Asked about the same things day after day, Luna would
    // sooner or later put all of them somewhere.
    let seen = store.looks()?.get(&0).map_or(0, |look| look.0);
    let fresh = |i: usize| i.checked_sub(known.len()).map_or_else(|| known[i].seq, |n| loose[n].2) > seen;
    if !(0..known.len() + loose.len()).any(fresh) {
        return store.sort(&[], &[], &[]);
    }

    let mut text = String::new();
    // Of those that share an icon, the one with most in it keeps it. The others get a new one.
    let folders = store.folders()?;
    let most = |i: usize| (files[i].len(), &known[i].id);
    let keeps = |i: usize| !known[i].icon.is_empty() && !(0..known.len()).any(|k| known[k].icon == known[i].icon && most(k) > most(i));
    for (i, (p, names)) in known.iter().zip(&files).enumerate() {
        if p.name.is_empty() {
            let _ = writeln!(text, "{}. Asked for by the person: {}", i + 1, p.about);
            continue;
        }
        // Forty of them, spread over the whole time.
        let some: Vec<&str> = (0..names.len().min(40)).map(|n| names[n * names.len() / names.len().min(40)].as_str()).collect();
        let icon = if keeps(i) { &p.icon } else { "no icon" };
        let _ = writeln!(text, "{}. {}{} ({icon}; {}): {}, such as {}", i + 1, p.name, listed(&folders, &p.id), p.about, names.len(), some.join("; "));
    }
    for p in elsewhere(store)? {
        let _ = writeln!(text, "On another computer: {} ({}; {})", p.name, p.icon, p.about);
    }
    let free: Vec<&str> = ICONS.iter().copied().filter(|icon| !(0..known.len()).any(|i| known[i].icon == *icon && keeps(i))).collect();
    let _ = writeln!(text, "Icons that no project has yet: {}", free.join(", "));
    text += "Single pieces of work:\n";
    for (i, (_, line, _)) in loose.iter().enumerate() {
        let _ = writeln!(text, "{}. {line}", known.len() + i + 1);
    }
    let rules = format!("{}\n{}\n{FAR_ANSWER}", FAR.replace("{LEVELS}", LEVELS), pictures());
    // What is put together once stays together, so Luna is asked twice and only what both answers agree on is done.
    let mut lists = Vec::new();
    for _ in 0..2 {
        let answer = model::ask(store, &rules, &text, &[]).await?;
        let list = answer["projects"].as_array().ok_or_else(|| chatgpt::Trouble::Answer("no projects".into()))?;
        lists.push(list.iter().map(|v| (v.clone(), numbers(&v["of"]).collect::<Vec<_>>())).collect::<Vec<_>>());
    }
    let agreed = |of: &[usize]| -> Vec<usize> {
        let both = lists[1].iter().map(|(_, other)| of.iter().copied().filter(|i| other.contains(i)).collect::<Vec<_>>());
        let both = both.max_by_key(Vec::len).unwrap_or_default();
        let own: Vec<usize> = of.iter().copied().filter(|i| *i < known.len()).collect();
        // A project on its own only gets its icon, so one answer is enough for that.
        if own.len() == 1 && !both.contains(&own[0]) { own } else { both }
    };

    let mut projects: Vec<Project> = Vec::new();
    let (mut joined, mut placed): (Vec<(String, String)>, Vec<(String, String)>) = Default::default();
    let mut used = vec![false; known.len() + loose.len()];
    // The second answer still helps with an icon that is missing in the first.
    for (v, of) in lists[0].iter().chain(lists[1].iter().filter(|(_, of)| matches!(of[..], [i] if i < known.len()))) {
        let mut of = agreed(of);
        of.retain(|i| *i < used.len());
        of.retain(|i| !std::mem::replace(&mut used[*i], true));
        let (mut of, mut single): (Vec<usize>, Vec<usize>) = of.into_iter().partition(|i| *i < known.len());
        // The one with most in it goes on, so that what a person changed about it stays. One they asked for always does.
        let lead = of.iter().copied().max_by_key(|i| (known[*i].name.is_empty(), most(*i)));
        let named = known.iter().position(|p| !p.name.is_empty() && same(&p.name, &model::text(v, "name")));
        let Some(project) = (match lead.or(named) {
            Some(i) => {
                of.retain(|n| *n != i && (fresh(*n) || fresh(i)));
                single.retain(|n| fresh(*n) || fresh(i));
                let old = &known[i];
                let new = told(v, Some(old.clone())).map(|p| if keeps(i) { Project { icon: old.icon.clone(), ..p } } else { p });
                // Only projects that are put together get a name for both.
                new.map(|p| if of.is_empty() && !old.name.is_empty() { Project { icon: p.icon, ..old.clone() } } else { p })
            }
            // One piece of work alone doesn't make a new project.
            None => told(v, None).filter(|_| single.len() > 1 && single.iter().any(|n| fresh(*n))),
        }) else { continue };
        for i in of {
            joined.push((known[i].id.clone(), project.id.clone()));
            projects.push(Project { gone: true, ..known[i].clone() });
        }
        placed.extend(single.iter().map(|n| (loose[*n - known.len()].0.clone(), project.id.clone())));
        projects.push(project);
    }
    projects.retain(|p| known.iter().all(|k| (&k.id, &k.name, &k.icon, &k.about, k.gone) != (&p.id, &p.name, &p.icon, &p.about, p.gone)));
    store.sort(&projects, &joined, &placed)
}

/// Sorts one day.
async fn gather(store: &Store, day: (i64, i64)) -> Result<()> {
    let (from, to) = day;
    let entries = store.between(from, to)?;
    let seen = entries.iter().map(|e| e.seq).max().unwrap_or(0);

    let (earlier, during, later) = (store.works(from - WEEK, from)?, store.works(from, to)?, store.works(to, to + WEEK)?);
    let old = store.alike(&entries, from - WEEK)?;
    // What is open on another computer says nothing about a day long ago.
    let others = if to + WEEK > now() { others(store)? } else { Vec::new() };
    let has = |works: &[Work], id: &str| works.iter().any(|w| w.id == id);
    let mut known: Vec<Work> = Vec::new();
    for w in during.iter().chain(&later).chain(earlier.iter().take(40)).chain(old.iter().take(20)).chain(&others) {
        if !has(&known, &w.id) {
            known.push(w.clone());
        }
    }
    let all = store.works(0, i64::MAX)?;
    let mut projects: Vec<Project> = store.projects()?.into_iter().filter(|p| !p.name.is_empty()).collect();
    let elsewhere = elsewhere(store)?;

    let rules = format!("{}{}\n{DAY_ANSWER}", DAY.replace("{LEVELS}", LEVELS), pictures());
    let (mut works, mut new): (Vec<Work>, Vec<Project>) = Default::default();
    let mut place: Vec<Option<(String, String)>> = vec![None; entries.len()];
    for again in [false, true] {
        // On a long day the answer forgets a few. It is asked once more for those alone.
        let left: Vec<usize> =
            (0..entries.len()).filter(|i| !again || place[*i].is_none() && entries[*i].work.is_empty() && entries[*i].category != "Idle").collect();
        if left.is_empty() {
            break;
        }
        let asked: Vec<&Entry> = left.iter().map(|i| &entries[*i]).collect();
        known.retain(|w| !has(&works, &w.id));
        known.splice(0..0, works.iter().cloned());
        let answer = model::ask(store, &rules, &question(store, from, &asked, &known, &projects, &elsewhere)?, &[]).await?;
        let list = answer["work"].as_array().ok_or_else(|| chatgpt::Trouble::Answer("no pieces of work".into()))?;
        for v in list {
            let mut mine: Vec<(usize, String)> = Vec::new();
            for step in v["steps"].as_array().into_iter().flatten() {
                let of = numbers(&step["of"]).filter_map(|n| left.get(n).copied()).filter(|i| place[*i].is_none());
                mine.extend(of.map(|i| (i, model::text(step, "name"))));
            }
            mine.sort();
            mine.dedup_by_key(|m| m.0);
            if mine.is_empty() {
                continue;
            }
            let named = v["is"].as_str().and_then(|w| w.strip_prefix('W')?.parse::<usize>().ok()?.checked_sub(1)).and_then(|i| known.get(i));
            // Where most of these entries were already. A piece of work keeps its id from one look to the next.
            let mut were: HashMap<&str, usize> = HashMap::new();
            for id in mine.iter().map(|(i, _)| entries[*i].work.as_str()).filter(|id| !id.is_empty() && !has(&works, id)) {
                *were.entry(id).or_default() += 1;
            }
            let was = were.into_iter().max_by_key(|(id, count)| (*count, Reverse(*id))).map(|(id, _)| id);
            let id = match (named, was) {
                // Two computers can find out at the same moment that they saw the same thing. Then the smaller id wins on both.
                (Some(w), Some(was)) if has(&others, &w.id) => was.min(&w.id).to_string(),
                (Some(w), _) => w.id.clone(),
                (None, Some(was)) => was.to_string(),
                // What has the same name in the same project is the same thing, however long ago it was.
                (None, None) => {
                    let filed = |w: &Work| projects.iter().find(|p| p.id == w.project).map_or(w.project.clone(), |p| p.name.clone());
                    let project = model::project(v);
                    let name = own(model::text(v, "name"), &project);
                    works.iter().chain(&known).chain(&all).find(|w| same(&w.name, &name) && same(&filed(w), &project)).map_or_else(random, |w| w.id.clone())
                }
            };
            if !has(&works, &id) {
                let old = known.iter().chain(&all).find(|w| w.id == id).cloned().unwrap_or_default();
                let mut work = Work { id: id.clone(), at: now(), gone: false, seq: 0, ..old };
                // Its last day knows where it stands.
                if !has(&later, &id) && !model::text(v, "now").is_empty() {
                    work.now = model::text(v, "now");
                }
                // The day with most of its entries says what it is, so that an afterthought doesn't rename it.
                if work.name.is_empty() || mine.len() as i64 > store.steps_outside(&id, day)? {
                    let name = model::project(v);
                    work.name = Some(own(model::text(v, "name"), &name)).filter(|n| !n.is_empty()).unwrap_or(work.name);
                    work.project = match projects.iter().find(|p| same(&p.name, &name)) {
                        Some(p) => p.id.clone(),
                        None if name.is_empty() => String::new(),
                        None => {
                            let told = answer["projects"].as_array().into_iter().flatten().find(|p| same(&model::text(p, "name"), &name)).and_then(|p| told(p, None));
                            let there = elsewhere.iter().find(|p| same(&p.name, &name)).cloned();
                            let project = Project { id: random(), at: now(), ..told.or(there).unwrap_or(Project { name, ..Project::default() }) };
                            new.push(project.clone());
                            projects.push(project);
                            projects.last().unwrap().id.clone()
                        }
                    };
                }
                if work.name.is_empty() {
                    continue;
                }
                works.push(work);
            }
            for (i, step) in mine {
                place[i] = Some((id.clone(), step));
            }
        }
    }

    let mut moved = Vec::new();
    for (e, place) in entries.into_iter().zip(place) {
        // An entry the answer leaves out stays where it was.
        if let Some((work, step)) = place.filter(|(work, step)| *work != e.work || *step != e.step) {
            moved.push(Entry { work, step, ..e });
        }
    }
    store.gather(day, seen, &new, &works, &moved)
}

/// The day as Luna reads it.
fn question(store: &Store, from: i64, entries: &[&Entry], known: &[Work], projects: &[Project], elsewhere: &[Project]) -> Result<String> {
    let mut text = String::from("Projects, with their folders in [ ]:\n");
    let folders = store.folders()?;
    for p in projects.iter().chain(elsewhere.iter().filter(|e| projects.iter().all(|p| !same(&p.name, &e.name)))) {
        let _ = writeln!(text, "{}{} ({}): {}", p.name, listed(&folders, &p.id), p.icon, p.about);
    }
    text += "Known pieces of work:\n";
    for (i, w) in known.iter().enumerate() {
        // On another computer a piece of work has the name of its project instead of the id.
        let project = projects.iter().find(|p| p.id == w.project).map_or(&w.project, |p| &p.name);
        let began = store.began(&w.id)?.map(|t| local(t).format(", since %-d %B").to_string()).unwrap_or_default();
        let _ = writeln!(text, "W{} [{project}] {}{began}: {}", i + 1, w.name, w.now);
    }
    let _ = writeln!(text, "The day, {}:", local(from).format("%A %-d %B"));
    let mut conversations: Vec<&str> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        // Entries of a conversation have ids that begin with it, followed by three numbers.
        let letter = e.id.rsplitn(4, ':').nth(3).map(|c| {
            let n = conversations.iter().position(|k| *k == c).unwrap_or_else(|| { conversations.push(c); conversations.len() - 1 });
            format!(" {}{}", (b'A' + (n % 26) as u8) as char, if n < 26 { String::new() } else { (n / 26).to_string() })
        });
        let work = known.iter().position(|w| w.id == e.work).map(|i| format!(" (W{}, {})", i + 1, e.step));
        // The first paragraph is what it was about. Imported entries go on minute by minute, and any glance in there could decide where they go.
        let summary = e.summary.split("\n\n").next().unwrap_or_default();
        let _ = writeln!(
            text, "{}. {}-{} {}{} [{}] {}: {}{}", i + 1, local(e.start).format("%H:%M"), local(e.end).format("%H:%M"), e.source,
            letter.unwrap_or_default(), e.project, e.title, summary, work.unwrap_or_default());
    }
    Ok(text)
}

/// A project as an answer describes it. One that is known already keeps its id.
fn told(v: &Value, old: Option<Project>) -> Option<Project> {
    let old = old.unwrap_or_else(|| Project { id: random(), at: now(), ..Project::default() });
    let or = |new: String, old: &str| if new.is_empty() { old.to_string() } else { new };
    let icon = Some(model::text(v, "icon")).filter(|i| ICONS.contains(&i.as_str())).unwrap_or_default();
    let p = Project { name: or(proper(model::text(v, "name")), &old.name), icon: or(icon, &old.icon), about: or(model::text(v, "about"), &old.about), ..old };
    (!p.name.is_empty()).then_some(p)
}

/// A name in small letters only is the name of a folder after all: "garden-planner" is "Garden planner".
fn proper(name: String) -> String {
    match name.chars().next() {
        Some(c) if !name.chars().any(char::is_uppercase) => c.to_uppercase().chain(name[c.len_utf8()..].replace(['-', '_'], " ").chars()).collect(),
        _ => name,
    }
}

fn numbers(v: &Value) -> impl Iterator<Item = usize> {
    v.as_array().into_iter().flatten().filter_map(|n| (n.as_u64()? as usize).checked_sub(1))
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A name without the project it stands under anyway: "Interface build" for "Strata interface build". What would say too little alone stays whole.
fn own(name: String, project: &str) -> String {
    let rest = name.get(..project.len()).filter(|start| !start.is_empty() && same(start, project)).map_or("", |start| &name[start.len()..]);
    let rest = rest.strip_prefix("'s").or(rest.strip_prefix("’s")).unwrap_or(rest).strip_prefix(' ').unwrap_or_default();
    match (rest.split_once(' '), rest.chars().next()) {
        (Some((word, _)), Some(c)) if c.is_lowercase() && !["and", "or", "for", "with", "in", "on", "to", "from", "by", "at"].contains(&word) => {
            c.to_uppercase().chain(rest[c.len_utf8()..].chars()).collect()
        }
        _ => name,
    }
}

fn random() -> String {
    format!("{:016x}", rand::random::<u64>())
}

/// What the phone said is going on at the person's other computers, with the names of the projects.
fn others(store: &Store) -> Result<Vec<Work>> {
    Ok(store.note("others")?.and_then(|n| serde_json::from_str(&n).ok()).unwrap_or_default())
}

/// The projects on the person's other computers.
fn elsewhere(store: &Store) -> Result<Vec<Project>> {
    Ok(store.note("elsewhere")?.and_then(|n| serde_json::from_str(&n).ok()).unwrap_or_default())
}
