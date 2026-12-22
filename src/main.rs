//! Strata turns screen activity and coding conversations into one timeline for your phone.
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
mod store;

use anyhow::{Result, bail};
use config::Config;
use std::sync::Arc;
use store::Store;

const HELP: &str = "\
strata setup          sign in, start at login, choose what to read, pair a phone
strata pair           show a code for another phone
strata phones         list paired phones
strata forget <name>  stop a phone from connecting
strata status         show what is working and what needs attention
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
        "status" => setup::status(),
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
        let work = work(store.clone(), config);
        tokio::spawn(async {
            if let Err(e) = work.await {
                eprintln!("Error: {e:?}");
            }
            std::process::exit(1);
        });
        // macOS wants the menu bar icon on the main thread.
        menu_mac::show(store);
        return Ok(());
    }
    work(store, config).await
}

async fn work(store: Arc<Store>, config: Arc<Config>) -> Result<()> {
    tokio::try_join!(
        link::serve(store.clone(), config.clone()),
        screen::watch(store.clone(), config.clone()),
        conversations::watch(store.clone(), config.clone()),
        memory::watch(store.clone()),
        home::watch(store.clone()),
    )?;
    Ok(())
}
