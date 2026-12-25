//! The camera of a Mac: a panel that shows what it sees until it has seen the code of a computer.

use std::cell::OnceCell;

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSBackingStoreType, NSButton, NSFont, NSPanel, NSTextAlignment, NSTextField, NSView, NSWindowStyleMask};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureMetadataOutput, AVCaptureMetadataOutputObjectsDelegate, AVCaptureSession,
    AVCaptureVideoPreviewLayer, AVLayerVideoGravityResizeAspectFill, AVMediaTypeVideo, AVMetadataMachineReadableCodeObject, AVMetadataObject, AVMetadataObjectTypeQRCode,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString, ns_string};

use crate::base::base;

struct Parts {
    panel: Retained<NSPanel>,
    session: Retained<AVCaptureSession>,
    /// Starts and stops the camera, which takes a moment.
    queue: DispatchRetained<DispatchQueue>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "StrataLens"]
    #[ivars = OnceCell<Parts>]
    struct Lens;

    unsafe impl NSObjectProtocol for Lens {}

    unsafe impl AVCaptureMetadataOutputObjectsDelegate for Lens {
        #[unsafe(method(captureOutput:didOutputMetadataObjects:fromConnection:))]
        fn seen(&self, _: &AVCaptureMetadataOutput, found: &NSArray<AVMetadataObject>, _: &AVCaptureConnection) {
            let codes = found.iter().filter_map(|code| code.downcast::<AVMetadataMachineReadableCodeObject>().ok());
            if codes.filter_map(|code| unsafe { code.stringValue() }).any(|words| base().scanned(words.to_string())) {
                self.shut();
            }
        }
    }

    impl Lens {
        #[unsafe(method(close:))]
        fn close(&self, _: Option<&AnyObject>) {
            self.shut();
        }
    }
);

/// A session may be started and stopped from any one thread.
struct Moved(Retained<AVCaptureSession>);
unsafe impl Send for Moved {}

impl Moved {
    fn run(self, on: bool) {
        unsafe { if on { self.0.startRunning() } else { self.0.stopRunning() } }
    }
}

thread_local! {
    /// The panel that is open. Nothing else holds on to it.
    static OPEN: std::cell::RefCell<Option<Retained<Lens>>> = const { std::cell::RefCell::new(None) };
}

impl Lens {
    fn shut(&self) {
        let Some(parts) = self.ivars().get() else { return };
        let session = Moved(parts.session.clone());
        parts.queue.exec_async(move || session.run(false));
        if let Some(window) = parts.panel.sheetParent() {
            window.endSheet(&parts.panel);
        }
        parts.panel.orderOut(None);
        // The camera or the button is still calling it.
        let me = MainOnly(OPEN.with_borrow_mut(Option::take));
        DispatchQueue::main().exec_async(move || drop(me));
    }
}

/// Goes back to the main thread only.
struct MainOnly(#[allow(dead_code)] Option<Retained<Lens>>);
unsafe impl Send for MainOnly {}

const WIDE: f64 = 420.0;
const EDGE: f64 = 16.0;

/// Opens the panel over the window.
pub fn look() {
    let Some(main) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(main);
    let Some(window) = app.keyWindow().or_else(|| app.mainWindow()).filter(|window| window.attachedSheet().is_none()) else { return };
    let lens: Retained<Lens> = unsafe { msg_send![super(Lens::alloc(main).set_ivars(OnceCell::new())), init] };
    let session = unsafe { AVCaptureSession::new() };
    let trouble = unsafe { open(&session, &lens) }.err();

    let side = WIDE - 2.0 * EDGE;
    let picture = if trouble.is_some() { 0.0 } else { side + EDGE };
    let size = NSSize::new(WIDE, picture + 124.0);
    let frame = |x: f64, y: f64, w: f64, h: f64| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(main), NSRect::new(NSPoint::ZERO, size), NSWindowStyleMask::Titled, NSBackingStoreType::Buffered, false);
    unsafe { panel.setReleasedWhenClosed(false) };
    let Some(ground) = panel.contentView() else { return };

    if trouble.is_none() {
        let view = NSView::initWithFrame(NSView::alloc(main), frame(EDGE, 124.0, side, side));
        let layer = unsafe { AVCaptureVideoPreviewLayer::layerWithSession(&session) };
        if let Some(fill) = unsafe { AVLayerVideoGravityResizeAspectFill } {
            unsafe { layer.setVideoGravity(fill) };
        }
        layer.setCornerRadius(12.0);
        layer.setMasksToBounds(true);
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        ground.addSubview(&view);
    }
    let words = NSTextField::wrappingLabelWithString(&NSString::from_str(trouble.unwrap_or("Point the camera at the code on the other computer")), main);
    words.setAlignment(NSTextAlignment::Center);
    words.setFont(Some(&NSFont::systemFontOfSize(14.0)));
    words.setFrame(frame(EDGE, 64.0, side, 44.0));
    ground.addSubview(&words);
    let close = unsafe { NSButton::buttonWithTitle_target_action(ns_string!("Close"), Some(&lens), Some(sel!(close:)), main) };
    close.setKeyEquivalent(ns_string!("\u{1b}"));
    close.setFrame(frame((WIDE - 120.0) / 2.0, 16.0, 120.0, 32.0));
    ground.addSubview(&close);

    let queue = DispatchQueue::new("strata.camera", None);
    if trouble.is_none() {
        let session = Moved(session.clone());
        queue.exec_async(move || session.run(true));
    }
    window.beginSheet_completionHandler(&panel, None);
    _ = lens.ivars().set(Parts { panel, session, queue });
    OPEN.set(Some(lens));
}

/// Joins the camera to the part that reads codes, or says why that can't be.
unsafe fn open(session: &AVCaptureSession, lens: &Lens) -> Result<(), &'static str> {
    const NONE: &str = "No camera can be used here. Paste the address instead.";
    const CLOSED: &str = "Strata may not use the camera. Allow it in System Settings under Privacy & Security, or paste the address instead.";
    unsafe {
        let film = AVMediaTypeVideo.ok_or(NONE)?;
        if matches!(AVCaptureDevice::authorizationStatusForMediaType(film), AVAuthorizationStatus::Denied | AVAuthorizationStatus::Restricted) {
            return Err(CLOSED);
        }
        let camera = AVCaptureDevice::defaultDeviceWithMediaType(film).ok_or(NONE)?;
        // The Mac asks the person here, the first time.
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&camera).map_err(|_| CLOSED)?;
        let output = AVCaptureMetadataOutput::new();
        if !session.canAddInput(&input) || !session.canAddOutput(&output) {
            return Err(NONE);
        }
        session.addInput(&input);
        session.addOutput(&output);
        // Asking for a kind it does not know ends the app.
        if !output.availableMetadataObjectTypes().iter().any(|kind| &*kind == AVMetadataObjectTypeQRCode) {
            return Err(NONE);
        }
        output.setMetadataObjectsDelegate_queue(Some(ProtocolObject::from_ref(lens)), Some(DispatchQueue::main()));
        output.setMetadataObjectTypes(Some(&NSArray::from_slice(&[AVMetadataObjectTypeQRCode])));
    }
    Ok(())
}
