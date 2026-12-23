//! Pieces of work: entries with the same goal, gathered under one name.
//!
//! What belongs together only shows from a distance, so Luna reads a whole day at once. The day that is going on is read
//! again while entries come in, and any other day when something in it changed. The first time, that is every day.
use crate::{chatgpt, model, store::{Entry, Store, Work, now}};
use anyhow::Result;
use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone};
use std::{cmp::Reverse, collections::HashMap, fmt::Write, sync::Arc, time::Duration};

/// The phone has a picture for each of these.
const ICONS: &[&str] = &[
    "code", "terminal", "phone", "computer", "server", "web", "design", "picture", "video", "music", "game", "writing", "book", "course",
    "search", "science", "chart", "list", "calendar", "chat", "mail", "people", "briefcase", "shop", "money", "box", "home", "health",
    "sport", "travel", "food", "tool", "lock",
];

const PROMPT: &str = "\
You read one day of a person's timeline, made of small steps, and gather the steps into pieces of work.
A piece of work is everything done towards one goal: building one feature, preparing one talk, choosing one flat. It can go on for minutes or for days, and across apps and conversations. Steps belong together when they push the same goal forward, also when one was planning, one was doing and one was checking. Steps do not belong together just because they share a project, an app, a kind of activity or the hour. A project usually has several pieces of work: keep different goals apart. When a conversation (the letter after the app) turns to another goal, its steps belong to different pieces of work.
Look at the whole day before you decide. Ask of every piece of work: could the person say in one short sentence what it was for? If that sentence needs an \"and\", it is two pieces of work. A day spent on one project has several of them too: when one piece of work gets more than about twenty steps, look for the hours in which the goal changed, for example from finding out what to make, to making it, to giving it a new design, to preparing how to present it.
Pieces of work that are already known come first, each with a W number. When the day goes on with the goal of one of them, put its number in \"is\" and keep its name, unless the goal is clearer now. Leave \"is\" empty for a new goal, also when it is in the same project. A step with a W number behind it was put there earlier. Leave it there unless its goal is another one. When two known ones turn out to share their goal, because one made a thing and the other went on with the same thing, gather the steps of both under the earlier one.
Steps from the days before that belong to nothing yet can come next. Use one only when it shares its goal with a step of the day itself.
A step that shares its goal with no other step stays alone: leave it out, unless it goes on with a known piece of work. Never list the same goal twice.
Give every piece of work a name of two to six plain words that says the goal, not the last thing done. \"now\" is one short sentence on where it stood at the end of the day. \"project\" is the one its steps have. When they have none, decide it from what the work is about. \"icon\" is the word from this list that suits the project as a whole, or the goal when there is no project: ";

const ANSWER: &str = "\
Answer only with JSON: {\"work\":[{\"is\":\"\",\"name\":\"\",\"project\":\"\",\"icon\":\"\",\"now\":\"\",\"steps\":[1,2,5]}]}. Every number of a step appears at most once in the whole answer.";

/// A day is read again at most this often.
const AGAIN: i64 = 15 * 60;
/// A piece of work can go on after a pause this long.
const WEEK: i64 = 7 * 86400;

pub async fn watch(store: Arc<Store>) -> Result<()> {
    loop {
        let day = next(&store)?;
        let result = match day {
            Some(day) => gather(&store, day).await,
            None => Ok(()),
        };
        if day.is_some() {
            model::report(&store, "pieces of work", &result);
        }
        tokio::time::sleep(Duration::from_secs(if result.is_err() { 900 } else { 30 })).await;
    }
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

async fn gather(store: &Store, day: (i64, i64)) -> Result<()> {
    let (from, to) = day;
    let today = store.between(from, to)?;
    let seen = today.iter().map(|e| e.seq).max().unwrap_or(0);
    // Something can begin with a single step in the evening.
    let mut steps = store.between(from - 2 * 86400, from)?;
    steps.retain(|e| e.work.is_empty());
    let before = steps.len();
    steps.extend(today);

    let (earlier, during, later) = (store.works(from - WEEK, from)?, store.works(from, to)?, store.works(to, to + WEEK)?);
    let elsewhere = if now() - to < WEEK { others(store)? } else { Vec::new() };
    let mut known: Vec<&Work> = Vec::new();
    for w in during.iter().chain(&later).chain(earlier.iter().take(40)).chain(&elsewhere) {
        if known.iter().all(|k| k.id != w.id) {
            known.push(w);
        }
    }

    let rules = format!("{PROMPT}{}.\n{}\n{ANSWER}", ICONS.join(", "), model::projects(store)?);
    let answer = model::ask(store, &rules, &question(from, &steps, before, &known), &[]).await?;
    let list = answer["work"].as_array().ok_or_else(|| chatgpt::Trouble::Answer("no pieces of work".into()))?;

    let has = |works: &[Work], id: &str| works.iter().any(|w| w.id == id);
    let mut works: Vec<Work> = Vec::new();
    let mut place: Vec<Option<String>> = vec![None; steps.len()];
    for v in list {
        let mut mine: Vec<usize> = v["steps"].as_array().into_iter().flatten().filter_map(|n| (n.as_u64()? as usize).checked_sub(1)).collect();
        mine.sort();
        mine.dedup();
        mine.retain(|i| place.get(*i).is_some_and(|p| p.is_none()));
        let named = v["is"].as_str().and_then(|w| w.strip_prefix('W')?.parse::<usize>().ok()?.checked_sub(1)).and_then(|i| known.get(i));
        if mine.iter().all(|i| *i < before) || (mine.len() == 1 && named.is_none()) {
            continue;
        }
        // Where most of these steps were already. A piece of work keeps its id from one look to the next.
        let mut were: HashMap<&str, usize> = HashMap::new();
        for id in mine.iter().map(|i| steps[*i].work.as_str()).filter(|id| !id.is_empty() && !has(&works, id)) {
            *were.entry(id).or_default() += 1;
        }
        let was = were.into_iter().max_by_key(|(id, count)| (*count, Reverse(*id))).map(|(id, _)| id);
        let id = match (named, was) {
            // Two computers can find out at the same moment that they saw the same thing. Then the smaller id wins on both.
            (Some(w), Some(was)) if has(&elsewhere, &w.id) => was.min(&w.id).to_string(),
            (Some(w), _) => w.id.clone(),
            (None, Some(was)) => was.to_string(),
            (None, None) => format!("{:016x}", rand::random::<u64>()),
        };
        let old = known.iter().find(|w| w.id == id).map(|w| (*w).clone()).unwrap_or_default();
        let mut work = Work { id: id.clone(), at: now(), gone: false, seq: 0, ..old };
        let set = |field: &mut String, new: String| if !new.is_empty() { *field = new };
        // Its last day knows where it stands.
        if !has(&later, &id) {
            set(&mut work.now, model::text(v, "now"));
        }
        // The day with most of its steps says what it is, so that an afterthought doesn't rename it.
        if work.name.is_empty() || mine.len() as i64 > store.steps_outside(&id, day)? {
            set(&mut work.name, model::text(v, "name"));
            set(&mut work.project, model::project(v));
            set(&mut work.icon, Some(model::text(v, "icon")).filter(|i| ICONS.contains(&i.as_str())).unwrap_or_default());
        }
        if work.name.is_empty() {
            continue;
        }
        for i in mine {
            place[i] = Some(id.clone());
        }
        if !has(&works, &id) {
            works.push(work);
        }
    }

    let mut moved = Vec::new();
    for (e, place) in steps.into_iter().zip(place) {
        // A step the answer leaves out stays where it was.
        if let Some(place) = place.filter(|p| *p != e.work) {
            moved.push((e.id, place));
        }
    }
    store.gather(day, seen, &works, &moved)
}

/// The day as Luna reads it.
fn question(from: i64, steps: &[Entry], before: usize, known: &[&Work]) -> String {
    let mut text = String::new();
    if !known.is_empty() {
        text += "Known pieces of work:\n";
    }
    for (i, w) in known.iter().enumerate() {
        let _ = writeln!(text, "W{} [{}] {}: {}", i + 1, w.project, w.name, w.now);
    }
    if before > 0 {
        text += "Steps from the days before that belong to nothing yet:\n";
    }
    let mut conversations: Vec<&str> = Vec::new();
    for (i, e) in steps.iter().enumerate() {
        if i == before {
            let _ = writeln!(text, "The day, {}:", local(from).format("%A %-d %B"));
        }
        // Entries of a conversation have ids that begin with it, followed by three numbers.
        let letter = e.id.rsplitn(4, ':').nth(3).map(|c| {
            let n = conversations.iter().position(|k| *k == c).unwrap_or_else(|| { conversations.push(c); conversations.len() - 1 });
            format!(" {}{}", (b'A' + (n % 26) as u8) as char, if n < 26 { String::new() } else { (n / 26).to_string() })
        });
        let work = known.iter().position(|w| w.id == e.work).map(|i| format!(" (W{})", i + 1));
        let _ = writeln!(
            text, "{}. {}-{} {}{} [{}] {}: {}{}", i + 1, local(e.start).format("%H:%M"), local(e.end).format("%H:%M"), e.source,
            letter.unwrap_or_default(), e.project, e.title, e.summary, work.unwrap_or_default());
    }
    text
}

/// What the phone said is going on at the person's other computers.
fn others(store: &Store) -> Result<Vec<Work>> {
    Ok(store.note("others")?.and_then(|n| serde_json::from_str(&n).ok()).unwrap_or_default())
}
