//! Receive "open this file" requests from Finder (double-click, Open With,
//! dropping a file on the Dock icon).
//!
//! winit's application delegate does not implement `application:openURLs:`,
//! so we add that method to `NSObject` before the app starts. AppKit asks the
//! app delegate (an `NSObject` subclass) whether it responds to the selector,
//! and our implementation queues the paths for the UI to pick up.

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use objc2_foundation::{NSArray, NSURL};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

unsafe extern "C-unwind" fn open_urls(_this: *mut AnyObject, _cmd: Sel, _app: *mut AnyObject, urls: *mut NSArray<NSURL>) {
    let Some(urls) = (unsafe { urls.as_ref() }) else { return };
    let mut q = QUEUE.lock().unwrap();
    for url in urls.iter() {
        if let Some(path) = url.path() {
            q.push(PathBuf::from(path.to_string()));
        }
    }
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

pub fn install_open_handler() {
    let Some(cls) = AnyClass::get(c"NSObject") else { return };
    unsafe {
        let imp: Imp = std::mem::transmute(open_urls as unsafe extern "C-unwind" fn(_, _, _, _));
        objc2::ffi::class_addMethod(
            cls as *const AnyClass as *mut AnyClass,
            sel!(application:openURLs:),
            imp,
            c"v@:@@".as_ptr(),
        );
    }
}

pub fn set_context(ctx: &eframe::egui::Context) {
    let _ = CTX.set(ctx.clone());
}

pub fn take_opened() -> Vec<PathBuf> {
    std::mem::take(&mut *QUEUE.lock().unwrap())
}
