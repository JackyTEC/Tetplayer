//! macOS only: files opened with Tetplayer from Finder or dropped on its Dock
//! icon. Windows and Linux pass those on the command line; macOS sends them to
//! the running app as messages, which winit does not pass on.
//!
//! winit owns the application delegate, the object macOS asks to open files,
//! so this adds the missing `application:openURLs:` method to its class.

use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

use block2::RcBlock;
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSApplicationWillFinishLaunchingNotification};
use objc2_foundation::{
    ns_string, NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSString,
    NSUserDefaults, NSURL,
};

/// Files waiting for the app. The first ones arrive before it has a window.
static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Call before the window is created.
pub fn listen_for_files() {
    // Without this, macOS also reports command-line arguments as files to
    // open, and they would be imported twice.
    let no = NSNumber::new_bool(false);
    let defaults: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_slices(&[ns_string!("NSTreatUnknownArgumentsAsOpen")], &[&**no]);
    // SAFETY: the dictionary maps a string to a number, as defaults expect.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };

    // At this point in the launch winit's delegate is in place, and files the
    // app was started with have not been delivered yet.
    let block = RcBlock::new(|_: NonNull<NSNotification>| add_open_method());
    // SAFETY: the notification is posted on the main thread, where the block
    // runs. The observer is never removed.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationWillFinishLaunchingNotification),
            None,
            None,
            &block,
        );
    }
}

/// `wake` is called when files arrive, so the app looks for them.
pub fn on_files(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKE.set(Box::new(wake));
}

pub fn take_files() -> Vec<PathBuf> {
    std::mem::take(&mut *OPENED.lock().unwrap())
}

fn add_open_method() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(delegate) = app.delegate() else {
        log::warn!("No application delegate; files opened from Finder are ignored");
        return;
    };
    let object: &AnyObject = (*delegate).as_ref();
    let class = object.class() as *const _ as *mut _;
    let method: extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>) = open_urls;
    // SAFETY: the function has the signature the type string describes: no
    // result, then self, the selector and two objects.
    let added = unsafe {
        let imp = std::mem::transmute::<
            extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>),
            Imp,
        >(method);
        class_addMethod(class, sel!(application:openURLs:), imp, c"v@:@@".as_ptr())
    };
    if !added.as_bool() {
        log::warn!("Could not listen for files opened from Finder");
        return;
    }
    // AppKit notes which methods a delegate has when it is set.
    app.setDelegate(None);
    app.setDelegate(Some(&delegate));
}

extern "C-unwind" fn open_urls(
    _this: &AnyObject,
    _cmd: Sel,
    _app: &NSApplication,
    urls: &NSArray<NSURL>,
) {
    let paths = urls
        .iter()
        .filter(|u| u.isFileURL())
        .filter_map(|u| u.path())
        .map(|p| PathBuf::from(p.to_string()));
    OPENED.lock().unwrap().extend(paths);
    if let Some(wake) = WAKE.get() {
        wake();
    }
}
