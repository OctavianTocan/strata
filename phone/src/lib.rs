//! Strata on the phone: one timeline of what the person did on all their computers.

mod base;
#[cfg(not(target_arch = "wasm32"))]
mod book;
#[cfg(target_os = "macos")]
mod camera;
mod chat;
mod computers;
mod days;
mod dock;
mod feel;
mod find;
mod frame;
mod glass;
mod home;
mod icons;
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
mod lens;
mod link;
mod look;
mod meet;
#[cfg(target_arch = "wasm32")]
mod page;
mod projects;
mod shapes;
mod sheets;
mod side;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod stage;
mod state;
#[cfg(target_os = "android")]
mod native;
mod record;
mod run;
mod search;
mod store;
mod tasks;
mod timeline;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod window;
mod written;

use base::base;
use rune::{App, AppSpec, Key};
use state::State;

static FONTS: &[&[u8]] = &[include_bytes!("../fonts/flex.ttf")];

pub fn run() {
    let app = App::new(AppSpec {
        fonts: FONTS,
        families: ("Google Sans Flex", "ui-monospace"),
        setup: Some(|_, waker| {
            look::count_to_24(base().start.full);
            base().watch(waker);
        }),
        poll: Some(|s, _, tx| {
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            let shown = stage::next(s, tx);
            #[cfg(any(target_os = "android", target_arch = "wasm32"))]
            let shown = false;
            state::poll(s, tx) | shown
        }),
        on_key: Some(|s, event, tx| {
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            if window::key(s, event, tx) {
                return true;
            }
            event.key == Key::Escape && s.back(tx)
        }),
        min_size: Some((360.0, 480.0)),
        ..AppSpec::new("Strata", (480.0, 820.0), State::default, frame::view)
    })
    // A window on a computer stays connected behind others, so that it is up to date when it comes back.
    .on_visibility(|_, on, _| base().link.show(on || cfg!(not(any(target_os = "android", target_arch = "wasm32")))))
    .on_network_change(|_, _, _| base().link.network())
    .on_open_url(|_, link, _| _ = base().met(link.to_string(), false));
    // On a Mac the pages reach up to the edge of the window.
    #[cfg(target_os = "macos")]
    let app = app.titlebar(rune::Titlebar::new(36.0));
    #[cfg(target_arch = "wasm32")]
    let app = app.on_url_change(|_, _, _| page::arrived());
    if base().start.plain { app.run() } else { app.effect_compositor(glass::Glass::default()).run() };
}

#[cfg(target_os = "android")]
rune::android_main!(run);

/// Opens Strata in a window. `STRATA_DB` names another record to show, for pictures and films.
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub fn start() -> anyhow::Result<()> {
    let other = std::env::var_os("STRATA_DB");
    let own = other.is_none();
    let file = other.map_or_else(window::file, |file| Ok(file.into()))?;
    base::begin(base::Start { name: String::from("Strata's window"), ..Default::default() }, |_| store::Store::open(&file))?;
    if own {
        window::meet();
    }
    run();
    Ok(())
}
