//! The app in a browser. Its record lives in memory and is copied to the page's own storage a moment after each change.

use crate::{
    base::{self, Start, base},
    store::Store,
};
use anyhow::{Result, anyhow};
use n0_future::time::sleep;
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/page.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn kept() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn keep(record: Vec<u8>) -> Result<(), JsValue>;
    async fn plain() -> JsValue;
    fn name() -> String;
    fn say(text: String);
    fn full() -> bool;
    fn week() -> u32;
    fn scan(read: JsValue);
}

struct Console;

impl log::Log for Console {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            say(format!("{}: {}", record.target(), record.args()));
        }
    }

    fn flush(&self) {}
}

#[wasm_bindgen(start)]
async fn start() -> Result<(), JsValue> {
    if log::set_logger(&Console).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let (record, plain) = tokio::join!(kept(), plain());
    let record = record?;
    let record = (!record.is_undefined()).then(|| js_sys::Uint8Array::from(record).to_vec());
    open(record, plain.is_truthy()).map_err(|error| JsValue::from_str(&format!("{error:#}")))
}

fn open(record: Option<Vec<u8>>, plain: bool) -> Result<()> {
    let new = record.is_none();
    base::begin(Start { name: name(), plain, full: full(), week: week(), ..Default::default() }, |_| Store::copied(record.as_deref()))?;
    base().run.spawn(async move {
        let mut changes = base().store.changes.subscribe();
        if new {
            changes.mark_changed();
        }
        while changes.changed().await.is_ok() {
            sleep(Duration::from_millis(300)).await;
            changes.borrow_and_update();
            if let Err(error) = write().await {
                log::error!("the record wasn't kept: {error:#}");
            }
        }
    });
    arrived();
    crate::run();
    Ok(())
}

/// The address that strata pair shows brings a computer along behind its `#`. The address bar forgets that part at once.
pub fn arrived() {
    let Some(address) = rune::web::current_url() else { return };
    if let Some((page, _)) = address.split_once('#') {
        _ = rune::web::replace_url(page);
        base().met(address, false);
    }
}

/// Opens the camera until it has seen the code of a computer.
pub fn look() {
    let read = Closure::<dyn FnMut(Vec<u8>, u32) -> bool>::new(|grey: Vec<u8>, width: u32| crate::lens::read(&grey, width as usize).is_some_and(|words| base().scanned(words)));
    scan(read.into_js_value());
}

async fn write() -> Result<()> {
    keep(base().store.copy()?).await.map_err(|error| anyhow!("{error:?}"))
}
