//! Getting to know a computer: a sheet that says how far it is, and the small computer that flies to the button where all of them are found.

use std::cell::OnceCell;
use std::f32::consts::PI;
use std::sync::Arc;
use rune::time::Instant;
use std::time::Duration;

use rune::{Align, Beat, CubicBezier, Easing, El, Haptic, HapticOutcome, Icon, ImpactStrength, Sequence, Tx, col, el, icon, row, text};
use tokio::sync::oneshot;

use crate::base::base;
use crate::feel::{Press, main, swap};
use crate::frame::Room;
use crate::icons;
use crate::link::{self, Invite};
use crate::look::{self, Look};
use crate::sheets::{HALF, TOP};
use crate::state::{Sheet, State};
use crate::store::Host;

/// How a computer is added: by the code on its screen where there is a camera, or by the address below the code.
pub struct How {
    pub first: &'static str,
    pub button: &'static str,
    pub picture: Option<&'static Icon>,
    /// The address can be pasted as well.
    pub either: bool,
    again: &'static str,
    once_more: &'static str,
    shows: &'static str,
    /// What a computer calls the place this app runs in.
    pub place: &'static str,
}

#[cfg(target_os = "android")]
pub const HOW: How = How {
    first: "Run strata pair on your computer, then scan the code it shows.",
    button: "Scan the code",
    picture: Some(&icons::QR_CODE_SCANNER),
    either: false,
    again: "Run strata pair again on the computer and scan the new code.",
    once_more: "Scan again",
    shows: "What this computer records will show up on this phone.",
    place: "phone",
};

#[cfg(any(target_arch = "wasm32", target_os = "macos"))]
pub const HOW: How = How {
    first: "Run strata pair on your computer, then scan the code it shows or paste the address below it.",
    button: "Scan the code",
    picture: Some(&icons::QR_CODE_SCANNER),
    either: true,
    again: "Run strata pair again on the computer and use the new code.",
    once_more: "Scan again",
    shows: "What this computer records will show up here.",
    place: "app",
};

#[cfg(not(any(target_os = "android", target_arch = "wasm32", target_os = "macos")))]
pub const HOW: How = How {
    first: "Run strata pair on your computer, then paste the address it shows here.",
    button: "Paste the address",
    picture: None,
    either: false,
    again: "Run strata pair again on the computer and paste the new address.",
    once_more: "Paste the address",
    shows: "What this computer records will show up here.",
    place: "app",
};

/// Asks for the code of a computer.
pub fn add(s: &mut State, tx: &mut Tx) {
    #[cfg(target_os = "android")]
    return crate::native::ask("scan");
    #[cfg(target_arch = "wasm32")]
    return crate::page::look();
    #[cfg(target_os = "macos")]
    return crate::camera::look();
    #[allow(unreachable_code)]
    paste(s, tx);
}

/// Takes the address of a computer from the clipboard.
pub fn paste(s: &mut State, tx: &mut Tx) {
    s.asked = true;
    tx.request_paste();
}

/// The second way, below the button for the camera.
pub fn other(s: &State, look: &Look) -> El {
    let on = s.touch.on("paste");
    row()
        .touched("paste")
        .role("button")
        .h(48.0)
        .center()
        .radius(24.0)
        .fill(look.ink.alpha(if on { 0.08 } else { 0.0 }))
        .child(text("Paste the address").font(look::LABEL_LARGE).color(look.primary))
        .on_press(paste)
}

/// Takes an address that was pasted while nothing was being written.
pub fn pasted(s: &mut State, text: &str, _: &mut Tx) {
    let asked = std::mem::take(&mut s.asked);
    if !base().met(text.to_string(), false) && asked {
        let invite = Arc::new(Invite { host: Host::default(), code: String::new() });
        s.meeting = Some(Meeting { invite, step: Step::Wrong, answer: None });
        s.ask(Sheet::Meet, "");
    }
}

/// A computer whose code is known.
pub struct Meeting {
    invite: Arc<Invite>,
    pub step: Step,
    answer: Option<oneshot::Receiver<anyhow::Result<()>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A link brought the code, so the person decides.
    Offered,
    Going,
    /// The code has been used.
    Used,
    /// What was pasted is something else.
    Wrong,
    /// A browser can't call a computer that has no relay.
    Apart,
    Silent,
}

/// The small computer on its way to the button where all of them are found.
pub struct Flight {
    since: Instant,
    /// The sheet it leaves stood all the way up.
    high: bool,
    poses: OnceCell<Sequence>,
}

/// How long it flies, and how far below the edge of the sheet it starts.
const FLIGHT: Duration = Duration::from_millis(640);
const BELOW: f32 = 108.0;

impl Flight {
    pub fn show(&self, look: &Look, room: Room) -> El {
        let half = if self.high { 0.0 } else { (room.height * (1.0 - HALF) - room.top - TOP).max(0.0) };
        let from = [room.width / 2.0, room.top + TOP + half + BELOW];
        let to = [room.side + 22.0, room.top + 28.0];
        let poses = *self.poses.get_or_init(|| Sequence::new(beats(to[0] - from[0], to[1] - from[1])));
        tile(look).key("flight").absolute(from[0] - 32.0, from[1] - 32.0).sequence(poses).inert().a11y_hidden()
    }
}

/// Up first and then across, leaning a little, and gone in the last moment.
fn beats(x: f32, y: f32) -> &'static [Beat] {
    let ease = CubicBezier::new(0.5, 0.0, 0.2, 1.0);
    let steps = 24;
    let pose = |step| {
        let time: f32 = step as f32 / steps as f32;
        let on = ease.eval(time);
        Beat::new(FLIGHT.as_secs_f64() * f64::from(time))
            .translate(on * on * x, (1.0 - (1.0 - on) * (1.0 - on)) * y)
            .scale(1.0 + (44.0 / 64.0 - 1.0) * on)
            .rotate((PI * on).sin() * 18.0_f32.to_radians())
            .opacity(((1.0 - on) / 0.12).min(1.0))
            .easing(Easing::Linear)
    };
    // It wants them for good, and a computer is met about once.
    Box::leak((0..=steps).map(pose).collect())
}

impl Meeting {
    pub fn sheet(&self, s: &State, look: &'static Look) -> El {
        let name = &self.invite.host.name;
        let (title, more, button) = match self.step {
            Step::Offered => (format!("Connect to {name}?"), HOW.shows, Some("Connect")),
            Step::Going => (format!("Connecting to {name}"), "Keep Strata open for a moment.", None),
            Step::Used => (String::from("This code has been used"), HOW.again, Some(HOW.once_more)),
            Step::Wrong => (String::from("That is not a Strata address"), "Run strata pair on the computer and copy the address it shows.", Some("Paste the address")),
            Step::Apart => (format!("A browser can’t reach {name}"), "Browsers can’t connect to another device by themselves. Strata’s app for phones, Macs and Linux can.", None),
            Step::Silent => (format!("{name} did not answer"), "Check that it is awake and online, then try again.", Some("Try again")),
        };
        let words = col()
            .w_full()
            .gap(10.0)
            .child(text(title.clone()).font(look::HEADLINE).color(look.ink).wrap().align(Align::Center).w_full())
            .child(text(more).font(look::BODY_LARGE).color(look.soft).wrap().align(Align::Center).w_full().min_h(48.0));
        let step = self.step;
        let button = button.map(|words| {
            main(s, look, "meet", words, None, true).w_full().on_press(move |s: &mut State, tx: &mut Tx| {
                match step {
                    Step::Used => {
                        s.shut(tx);
                        add(s, tx);
                    }
                    Step::Wrong => {
                        s.shut(tx);
                        paste(s, tx);
                    }
                    _ => s.connect(),
                }
            })
        });
        col()
            .w_full()
            .px(16.0)
            .pb(4.0)
            .gap(14.0)
            .items_center()
            .child(tile(look).key("meet tile").opacity(if s.flight.is_some() { 0.0 } else { 1.0 }))
            .child(swap(title, 1.0, words).w_full())
            .children(button)
    }
}

/// The small computer.
fn tile(look: &Look) -> El {
    el().size(64.0, 64.0).center().radius(22.0).fill(look.pale).child(icon(&icons::LAPTOP_MAC, 28.0).color(look.on_pale))
}

impl State {
    /// A code has come. A scanned one was meant, one from a link is asked about.
    pub fn meet(&mut self, link: &str, scanned: bool) {
        let Some(invite) = Invite::read(link) else { return };
        let apart = cfg!(target_arch = "wasm32") && invite.host.relay.is_empty();
        self.meeting = Some(Meeting { invite: Arc::new(invite), step: if apart { Step::Apart } else { Step::Offered }, answer: None });
        self.ask(Sheet::Meet, "");
        if scanned && !apart {
            self.connect();
        }
    }

    fn connect(&mut self) {
        let Some(meeting) = &mut self.meeting else { return };
        let (tell, answer) = oneshot::channel();
        (meeting.step, meeting.answer) = (Step::Going, Some(answer));
        let invite = meeting.invite.clone();
        base().run.spawn(async move {
            _ = tell.send(base().link.pair(&invite).await);
            base().wake();
        });
    }

    pub fn met(&mut self, tx: &mut Tx) {
        tx.haptic(Haptic::Notify(HapticOutcome::Success));
        self.flight = Some(Flight { since: Instant::now(), high: self.risen, poses: OnceCell::new() });
        tx.wake_after(FLIGHT);
        self.shut(tx);
    }

    /// True when the small computer has arrived.
    pub fn landed(&mut self, tx: &mut Tx) -> bool {
        let there = self.flight.as_ref().is_some_and(|flight| flight.since.elapsed() >= FLIGHT);
        if there {
            self.flight = None;
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        }
        there
    }

    /// True when the computer has answered, or did not.
    pub fn heard(&mut self, tx: &mut Tx) -> bool {
        let Some(meeting) = &mut self.meeting else { return false };
        let answer = match meeting.answer.as_mut().map(oneshot::Receiver::try_recv) {
            None | Some(Err(oneshot::error::TryRecvError::Empty)) => return false,
            Some(Err(oneshot::error::TryRecvError::Closed)) => Err(Step::Silent),
            Some(Ok(Ok(()))) => Ok(()),
            Some(Ok(Err(error))) => Err(if link::refused(&error) { Step::Used } else { Step::Silent }),
        };
        meeting.answer = None;
        match answer {
            Ok(()) => self.met(tx),
            Err(step) => {
                tx.haptic(Haptic::Notify(HapticOutcome::Error));
                meeting.step = step;
            }
        }
        true
    }
}
