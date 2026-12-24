//! The icon in the Mac menu bar: shows whether the screen is being recorded, and pauses it.
use crate::{setup, store::Store};
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBezierPath, NSColor, NSImage, NSImageCacheMode, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
};
use objc2_foundation::{NSActivityOptions, NSObject, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSTimer, ns_string};
use std::{cell::Cell, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Recording,
    Paused,
    Trouble,
}

struct Parts {
    store: Arc<Store>,
    icon: Retained<NSStatusItem>,
    line: Retained<NSMenuItem>,
    shown: Cell<Option<State>>,
}

define_class!(
    // SAFETY: NSObject may be subclassed freely, and `Menu` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Parts]
    struct Menu;

    impl Menu {
        #[unsafe(method(press:))]
        fn press(&self, _: &NSMenuItem) {
            let store = &self.ivars().store;
            if let Err(e) = store.set_note("paused", if store.paused() { "" } else { "yes" }) {
                eprintln!("menu: {e:#}");
            }
            self.refresh();
        }

        #[unsafe(method(open:))]
        fn open(&self, _: &NSMenuItem) {
            setup::open_page(&setup::window().display().to_string());
        }
    }

    // SAFETY: the protocol asks for nothing more.
    unsafe impl NSObjectProtocol for Menu {}

    // SAFETY: the method takes and returns what the protocol says.
    unsafe impl NSApplicationDelegate for Menu {
        /// Strata was opened in the Finder or in Spotlight. It runs already, so what the person wants to see is the timeline.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool {
            setup::open_page(&setup::window().display().to_string());
            false
        }
    }
);

impl Menu {
    fn refresh(&self) {
        let Parts { store, icon, line, shown } = self.ivars();
        let state = if store.paused() {
            State::Paused
        } else if store.note("trouble screen").ok().flatten().is_some_and(|t| !t.is_empty()) {
            State::Trouble
        } else {
            State::Recording
        };
        if shown.replace(Some(state)) == Some(state) {
            return;
        }
        line.setTitle(if state == State::Paused { ns_string!("Resume recording") } else { ns_string!("Pause recording") });
        if let Some(button) = icon.button(self.mtm()) {
            button.setImage(Some(&image(state)));
        }
    }
}

/// The logo, with a red dot while recording and a pause mark while paused.
fn image(state: State) -> Retained<NSImage> {
    let bar = |x: f64, y: f64, width: f64, height: f64| {
        let round = width.min(height) / 2.0;
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)), round, round).fill();
    };
    let draw = RcBlock::new(move |_: NSRect| {
        NSColor::labelColor().set();
        bar(4.5, 2.0, 10.5, 3.6);
        bar(1.0, 7.2, 14.0, 3.6);
        bar(1.0, 12.4, 10.0, 3.6);
        match state {
            State::Recording => {
                NSColor::systemRedColor().set();
                bar(12.5, 11.7, 5.0, 5.0);
            }
            State::Paused => {
                bar(12.8, 11.7, 1.7, 5.0);
                bar(15.8, 11.7, 1.7, 5.0);
            }
            State::Trouble => {}
        }
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(18.0, 18.0), true, &draw);
    // Draw again each time, so that it follows a menu bar that turns light or dark.
    image.setCacheMode(NSImageCacheMode::Never);
    image.setAccessibilityDescription(Some(match state {
        State::Recording => ns_string!("Strata is recording"),
        State::Paused => ns_string!("Strata is paused"),
        State::Trouble => ns_string!("Strata cannot record"),
    }));
    image
}

/// Shows the icon and handles clicks on it. Never returns; must be called on the main thread.
pub fn show(store: Arc<Store>) {
    let mtm = MainThreadMarker::new().expect("the menu runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // Without this macOS slows down programs that have no window.
    let _awake = NSProcessInfo::processInfo()
        .beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("Recording the screen"));

    // SAFETY: `press:` exists on the target set below and takes the menu item.
    let line = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &NSString::new(), Some(sel!(press:)), ns_string!("")) };
    let list = NSMenu::new(mtm);
    // SAFETY: `open:` exists on the target set below and takes the menu item.
    let open = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), ns_string!("Open Strata"), Some(sel!(open:)), ns_string!("")) };
    if setup::window().exists() {
        list.addItem(&open);
    }
    list.addItem(&line);
    let icon = NSStatusBar::systemStatusBar().statusItemWithLength(-2.0); // as wide as the bar is high
    icon.setMenu(Some(&list));

    let menu = Menu::alloc(mtm).set_ivars(Parts { store, icon, line, shown: Cell::new(None) });
    // SAFETY: this is how NSObject is initialized.
    let menu: Retained<Menu> = unsafe { msg_send![super(menu), init] };
    // SAFETY: `menu` lives until the program ends, because `run` does not return.
    unsafe {
        menu.ivars().line.setTarget(Some(&menu));
        open.setTarget(Some(&menu));
    }
    app.setDelegate(Some(ProtocolObject::from_ref(&*menu)));
    menu.refresh();
    let again = RcBlock::new({
        let menu = menu.clone();
        move |_| menu.refresh()
    });
    // SAFETY: the timer runs on the main thread, where it is made.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0, true, &again) };
    app.run();
}
