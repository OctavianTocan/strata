//! Pictures of the screen through ScreenCaptureKit, kept in memory.
use crate::store::now;
use anyhow::{Result, anyhow};
use block2::RcBlock;
use objc2::{AnyThread, rc::Retained};
use objc2_core_foundation::{CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSArray, NSError};
use objc2_image_io::{CGImageDestination, kCGImageDestinationLossyCompressionQuality};
use objc2_screen_capture_kit::*;
use std::{sync::mpsc, time::Duration};

const WIDTH: f64 = 1600.0;
const SMALL: (usize, usize) = (64, 36);

pub struct Picture {
    pub time: i64,
    pub jpeg: Vec<u8>,
    /// The same picture in 64 by 36 grey dots, for comparing.
    small: Vec<u8>,
}

impl Picture {
    /// The top row is left out: that is the menu bar with its clock.
    pub fn differs(&self, other: &Picture) -> bool {
        let dots = self.small.iter().zip(&other.small).skip(SMALL.0);
        dots.filter(|(a, b)| a.abs_diff(**b) > 8).count() >= 4
    }
}

pub fn allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Puts Strata in the list of apps in System Settings.
pub fn request() {
    CGRequestScreenCaptureAccess();
}

pub fn locked() -> bool {
    let Some(session) = CGSessionCopyCurrentDictionary() else { return true };
    let key = CFString::from_static_str("CGSSessionScreenIsLocked");
    unsafe { session.contains_ptr_key(&*key as *const _ as *const _) }
}

/// Seconds since the person last touched the keyboard, mouse or trackpad.
pub fn idle_seconds() -> f64 {
    CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(u32::MAX))
}

/// The screen with the pointer on it.
fn active_display() -> CGDirectDisplayID {
    let point = CGEvent::location(CGEvent::new(None).as_deref());
    let (mut display, mut count) = (0, 0);
    unsafe { CGGetDisplaysWithPoint(point, 1, &mut display, &mut count) };
    if count > 0 { display } else { CGMainDisplayID() }
}

fn why(e: *mut NSError) -> String {
    unsafe { e.as_ref() }.map_or("no reason given".into(), |e| e.localizedDescription().to_string())
}

pub fn capture(hide: &[String]) -> Result<Picture> {
    let (send, receive) = mpsc::channel::<Result<Picture, String>>();
    let hide = hide.to_vec();
    let found = RcBlock::new(move |content: *mut SCShareableContent, e: *mut NSError| {
        let Some(content) = (unsafe { content.as_ref() }) else {
            let _ = send.send(Err(why(e)));
            return;
        };
        unsafe {
            let displays = content.displays();
            let active = active_display();
            let Some(display) = displays.iter().find(|d| d.displayID() == active).or_else(|| displays.iter().next()) else {
                let _ = send.send(Err("no screen is on".into()));
                return;
            };
            let hidden: Vec<Retained<SCRunningApplication>> = content.applications().iter()
                .filter(|a| { let id = a.bundleIdentifier().to_string(); hide.iter().any(|h| id.starts_with(h.as_str())) })
                .collect();
            let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(), &display, &NSArray::from_retained_slice(&hidden), &NSArray::new(),
            );
            let (width, height) = (display.width() as f64, display.height() as f64);
            let scale = (WIDTH / width).min(1.0);
            let settings = SCStreamConfiguration::new();
            settings.setWidth((width * scale) as usize);
            settings.setHeight((height * scale) as usize);
            settings.setShowsCursor(false);
            let send = send.clone();
            let done = RcBlock::new(move |image: *mut CGImage, e: *mut NSError| {
                let picture = image.as_ref().ok_or_else(|| why(e)).and_then(|image| keep(image).ok_or("the picture could not be packed".into()));
                let _ = send.send(picture);
            });
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &settings, Some(&done));
        }
    });
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&found) };
    receive.recv_timeout(Duration::from_secs(15)).map_err(|_| anyhow!("the screen could not be read in time"))?.map_err(|e| anyhow!(e))
}

fn keep(image: &CGImage) -> Option<Picture> {
    let mut small = vec![0u8; SMALL.0 * SMALL.1];
    unsafe {
        let grey = CGColorSpace::new_device_gray()?;
        let page = CGBitmapContextCreate(small.as_mut_ptr().cast(), SMALL.0, SMALL.1, 8, SMALL.0, Some(&grey), CGImageAlphaInfo::None.0)?;
        let all = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: SMALL.0 as f64, height: SMALL.1 as f64 } };
        CGContext::draw_image(Some(&page), all, Some(image));
        drop(page);

        let data = CFMutableData::new(None, 0)?;
        let jpeg = CGImageDestination::with_data(&data, &CFString::from_static_str("public.jpeg"), 1, None)?;
        let quality = CFNumber::new_f64(0.6);
        let options: CFRetained<CFDictionary<CFString, CFNumber>> =
            CFDictionary::from_slices(&[kCGImageDestinationLossyCompressionQuality], &[&*quality]);
        jpeg.add_image(image, Some(options.as_opaque()));
        jpeg.finalize().then(|| Picture { time: now(), jpeg: data.to_vec(), small })
    }
}
