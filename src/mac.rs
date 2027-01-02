//! Quitting on a Mac. Cmd+Q, the Dock and shutting down end an app without closing its window first,
//! so the question about unsaved changes would never come.

use eframe::egui::Context;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, ffi, msg_send, sel};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static UNSAVED: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicBool = AtomicBool::new(false);
static WINDOW: OnceLock<Context> = OnceLock::new();

/// Answers `applicationShouldTerminate:`. 0 stays open, 1 quits.
unsafe extern "C-unwind" fn should_quit(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    if !UNSAVED.load(Relaxed) {
        return 1;
    }
    ASKED.store(true, Relaxed);
    if let Some(c) = WINDOW.get() {
        c.request_repaint();
    }
    0
}

/// The window library has no answer to that question, so this gives its delegate one. Main thread only.
pub fn ask_before_quitting(ctx: &Context) {
    let _ = WINDOW.set(ctx.clone());
    // SAFETY: called on the main thread while the app runs. The function has the signature that the types
    // string states: it returns an unsigned long and takes the object, the selector and the sender.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![app, delegate];
        let Some(d) = delegate.as_ref() else { return };
        let class = (d.class() as *const AnyClass).cast_mut();
        let f: unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize = should_quit;
        let f: Imp = std::mem::transmute(f);
        ffi::class_addMethod(class, sel!(applicationShouldTerminate:), f, c"Q@:@".as_ptr());
        // Set again, because the app notes what its delegate can answer when it gets it.
        let _: () = msg_send![app, setDelegate: delegate];
    }
}

/// True once after the person asked to quit with unsaved changes. Call it every frame.
pub fn quit_asked(unsaved: bool) -> bool {
    UNSAVED.store(unsaved, Relaxed);
    ASKED.swap(false, Relaxed)
}
