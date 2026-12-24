//! What lives as long as the app's process, whether the app is on the screen or only fetches something.

use crate::chat::Told;
use crate::{link::{Invite, Link}, record::Record, run::{Run, apart}, store::Store};
use anyhow::Result;
use n0_future::time::{Instant, sleep};
use serde::Deserialize;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// What only Android knows when the app starts.
#[derive(Default, Deserialize)]
pub struct Start {
    #[cfg(target_os = "android")]
    pub file: std::path::PathBuf,
    /// The phone's name, which the computers show.
    pub name: String,
    /// The last start died, so this one leaves out whatever a phone's graphics could stumble over.
    #[serde(default)]
    pub plain: bool,
    #[serde(default)]
    pub version: String,
    /// What the last update brought, until the person has seen it.
    #[serde(default)]
    pub news: Vec<News>,
    /// The phone counts to 24 hours.
    #[serde(default = "yes")]
    pub full: bool,
    /// The day a week starts with, from 0 for Monday.
    #[serde(default)]
    pub week: u32,
}

fn yes() -> bool {
    true
}

#[derive(Default, Deserialize)]
pub struct News {
    /// Minutes since 1970.
    pub code: i64,
    pub notes: Vec<String>,
}

pub struct Base {
    pub store: Arc<Store>,
    pub link: Arc<Link>,
    pub run: Run,
    pub start: Start,
    record: Mutex<Option<Arc<Record>>>,
    waker: Mutex<Option<rune::Waker>>,
    /// What the camera has read and the screen has not looked at yet.
    code: Mutex<Option<(String, bool)>>,
    /// What computers have said about conversations, until the screen takes it.
    told: Mutex<Vec<Told>>,
}

static BASE: OnceLock<Base> = OnceLock::new();

/// Something only the phone itself can do: the camera, or another page of Android.
pub fn ask(what: &'static str) {
    #[cfg(target_os = "android")]
    crate::native::ask(what);
    #[cfg(not(target_os = "android"))]
    log::info!("only a phone can {what}");
}

/// Everything starts here, once. The screen and the job that fetches things can both be the first one.
pub fn begin(start: Start, open: impl FnOnce(&Start) -> Result<Store>) -> Result<()> {
    static FIRST: Mutex<()> = Mutex::new(());
    let _first = FIRST.lock().unwrap_or_else(PoisonError::into_inner);
    if BASE.get().is_some() {
        return Ok(());
    }
    let store = Arc::new(open(&start)?);
    let link = Link::new(store.clone(), start.name.clone());
    let run = Run::new()?;
    let base = BASE.get_or_init(|| Base { store, link, run, start, record: Mutex::default(), waker: Mutex::default(), code: Mutex::default(), told: Mutex::default() });
    base.run.spawn(base.link.clone().live());
    base.run.spawn(async {
        let (mut changes, mut lines) = (base.store.changes.subscribe(), base.link.lines.subscribe());
        loop {
            changes.borrow_and_update();
            let begun = Instant::now();
            match apart(|| base.read()).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => log::error!("the record is unreadable: {error:#}"),
                Err(error) => log::error!("the record broke: {error}"),
            }
            base.wake();
            // A computer that has much to tell does so in hundreds of pieces. Between two of them the rest of the app comes first.
            sleep(begun.elapsed() * 4).await;
            loop {
                tokio::select! {
                    _ = changes.changed() => break,
                    _ = lines.changed() => base.wake(),
                }
            }
        }
    });
    Ok(())
}

pub fn base() -> &'static Base {
    BASE.get().expect("begin comes first")
}

impl Base {
    /// Leaves something for the screen and wakes it.
    pub fn tell(&self, told: Told) {
        self.told.lock().unwrap_or_else(PoisonError::into_inner).push(told);
        self.wake();
    }

    /// Takes what was left for the screen.
    pub fn told(&self) -> Vec<Told> {
        std::mem::take(&mut *self.told.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The newest record, as soon as the first one was made.
    pub fn record(&self) -> Option<Arc<Record>> {
        self.record.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn read(&self) -> Result<()> {
        let record = Record::new(self.store.all()?, self.store.hosts()?, self.store.wish()?.unwrap_or_default());
        if !record.painted.is_empty() {
            self.store.label(&record.painted)?;
        }
        *self.record.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(record));
        Ok(())
    }

    /// Tells the screen that there is something new to see.
    pub fn wake(&self) {
        if let Some(waker) = &*self.waker.lock().unwrap_or_else(PoisonError::into_inner) {
            waker();
        }
    }

    /// Takes a code from the camera if it is one of Strata's.
    pub fn scanned(&self, link: String) -> bool {
        self.met(link, true)
    }

    /// True when it is the code of a computer.
    pub fn met(&self, link: String, scanned: bool) -> bool {
        let ours = Invite::read(&link).is_some();
        if ours {
            *self.code.lock().unwrap_or_else(PoisonError::into_inner) = Some((link, scanned));
            self.wake();
        }
        ours
    }

    /// The code that has come, and whether it was scanned here.
    pub fn code(&self) -> Option<(String, bool)> {
        self.code.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// The screen is there. It says by itself when it goes and comes back, but not that it is there for the first time.
    pub fn watch(&self, waker: rune::Waker) {
        self.link.show(true);
        *self.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker);
    }

    /// Changes something the person decided, away from the screen's own thread.
    pub fn act(&'static self, act: impl FnOnce(&Store) -> Result<()> + Send + 'static) {
        self.run.spawn(async move {
            if let Err(error) = apart(move || act(&self.store)).await.flatten() {
                log::error!("not saved: {error:#}");
            }
        });
    }
}
