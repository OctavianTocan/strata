//! Strata on the phone: one timeline of what the person did on all their computers.

mod base;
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
mod link;
mod look;
mod meet;
mod projects;
mod shapes;
mod sheets;
mod side;
#[cfg(not(target_os = "android"))]
mod stage;
mod state;
#[cfg(target_os = "android")]
mod native;
mod record;
mod search;
mod store;
mod timeline;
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
            #[cfg(not(target_os = "android"))]
            let shown = stage::next(s, tx);
            #[cfg(target_os = "android")]
            let shown = false;
            state::poll(s, tx) | shown
        }),
        on_key: Some(|s, event, tx| event.key == Key::Escape && s.back(tx)),
        ..AppSpec::new("Strata", (412.0, 915.0), State::default, frame::view)
    })
    .on_visibility(|_, on, _| base().link.show(on))
    .on_network_change(|_, _, _| base().link.network())
    .on_open_url(|_, link, _| _ = base().met(link.to_string(), false));
    if base().start.plain { app.run() } else { app.effect_compositor(glass::Glass::default()).run() };
}

#[cfg(target_os = "android")]
rune::android_main!(run);

/// Shows a record that lies on this computer.
pub fn start(file: &std::path::Path) -> anyhow::Result<()> {
    base::begin(base::Start { file: file.into(), name: String::from("Computer"), ..Default::default() })?;
    run();
    Ok(())
}
