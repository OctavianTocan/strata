//! Strata turns screen activity and coding conversations into one timeline for your phone.
#[path = "../phone/src/book.rs"]
mod book;
mod chat;
mod chatgpt;
mod config;
mod conversations;
mod home;
mod link;
mod memory;
#[cfg(target_os = "macos")]
mod menu_mac;
mod model;
mod redact;
mod screen;
#[cfg(target_os = "macos")]
mod screen_mac;
mod setup;
mod sources;
mod store;
mod work;

use anyhow::{Context, Result, bail};
use config::Config;
use std::{collections::HashSet, sync::Arc};
use store::{Entry, Store};

const HELP: &str = "\
strata setup          sign in, start at login, choose what to read, pair a phone
strata pair           show a code for another phone
strata phones         list paired phones
strata forget <name>  stop a phone from connecting
strata status         show what is working and what needs attention
strata import <file>  add entries from a file, one JSON object per line
strata connect <address>  read messages, meetings and mail through your Executor
strata disconnect     stop reading other apps
strata login          sign in with ChatGPT again
strata logout         sign out of ChatGPT
strata uninstall      stop and remove the program, keep the timeline
strata run            run in the foreground (setup does this for you at login)";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str).unwrap_or("help") {
        "setup" => setup::setup().await,
        "run" => run().await,
        "pair" => link::pair(&Store::open()?, &Config::load()?).await,
        "phones" => {
            for phone in Store::open()?.phones()? {
                println!("{}", phone.name);
            }
            Ok(())
        }
        "forget" => {
            let name = args[1..].join(" ");
            match Store::open()?.forget_phone(&name)? {
                0 => bail!("no phone is called {name:?}"),
                _ => Ok(println!("{name} can no longer connect.")),
            }
        }
        "import" => match args.get(1) {
            Some(file) => import(&Store::open()?, file),
            None => bail!("name a file with one JSON object per line: id, start, end, title, summary, project, category, source"),
        },
        "status" => setup::status(),
        "connect" => match args.get(1) {
            Some(address) => sources::connect(address).await,
            None => bail!("name the address of your Executor, such as https://executor.sh/mcp"),
        },
        "disconnect" => sources::disconnect(),
        "login" => chatgpt::login().await,
        "logout" => chatgpt::logout().await,
        "uninstall" => setup::uninstall(),
        // The running program asks a fresh copy of itself, because macOS answers once per process.
        "screen-allowed" => std::process::exit(if screen::allowed() { 0 } else { 1 }),
        "version" | "--version" => Ok(println!("strata {}", env!("CARGO_PKG_VERSION"))),
        "help" | "--help" | "-h" => Ok(println!("{HELP}")),
        other => bail!("unknown command {other:?}\n\n{HELP}"),
    }
}

/// Adds entries from another program. Those already here stay as they are, so the same file can be read again.
fn import(store: &Store, file: &str) -> Result<()> {
    let mut known: HashSet<String> = store.between(i64::MIN, i64::MAX)?.into_iter().map(|e| e.id).collect();
    let mut new = Vec::new();
    for (i, line) in std::fs::read_to_string(file).context("could not read the file")?.lines().enumerate() {
        let mut e: Entry = serde_json::from_str(line).with_context(|| format!("line {} is not an entry", i + 1))?;
        if e.id.is_empty() || e.title.is_empty() || e.start <= 0 || e.end < e.start {
            bail!("line {} needs an id, a title, and a start and end in seconds", i + 1);
        }
        if known.insert(e.id.clone()) {
            e.title = redact::redact(&e.title);
            e.summary = redact::redact(&e.summary);
            new.push(e);
        }
    }
    store.put(&[], &new)?;
    Ok(println!("Added {} entries.", new.len()))
}

async fn run() -> Result<()> {
    let config = Arc::new(Config::load()?);
    let lock = std::fs::File::create(config::dir().join("lock"))?;
    if lock.try_lock().is_err() {
        bail!("Strata is already running");
    }
    let store = Arc::new(Store::open()?);
    println!("strata {} started on {}", env!("CARGO_PKG_VERSION"), config.name);
    #[cfg(target_os = "macos")]
    if config.screen && screen::allowed() {
        let all = everything(store.clone(), config);
        tokio::spawn(async {
            if let Err(e) = all.await {
                eprintln!("Error: {e:?}");
            }
            std::process::exit(1);
        });
        // macOS wants the menu bar icon on the main thread.
        menu_mac::show(store);
        return Ok(());
    }
    everything(store, config).await
}

async fn everything(store: Arc<Store>, config: Arc<Config>) -> Result<()> {
    tokio::try_join!(
        link::serve(store.clone(), config.clone()),
        screen::watch(store.clone(), config.clone()),
        conversations::watch(store.clone(), config.clone()),
        sources::watch(store.clone(), config.clone()),
        memory::watch(store.clone()),
        work::watch(store.clone()),
        home::watch(store.clone()),
    )?;
    Ok(())
}
