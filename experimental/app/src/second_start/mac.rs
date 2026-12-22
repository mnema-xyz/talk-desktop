//! macOS: the running copy is asked with the event the Dock sends when its icon is
//! clicked ("reopen"), which also brings back a window that was closed. A second
//! copy from another place (a new disk image beside an app that was updated under
//! its old name) is a program of its own to the system, so nothing else does this.
use super::{Answer, Other, no_answer};
use objc2::{ClassType, msg_send, rc::Retained, rc::autoreleasepool};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventSendOptions, NSLocale, NSString};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CORE_SUITE: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");
/// `kAEDoNotPromptForUserConsent`: this event needs no consent. Should a system
/// want one after all, it answers with one of the two errors below, not with a
/// question of its own.
const NO_PROMPT: usize = 0x0002_0000;
const CONSENT_ERRORS: [isize; 2] = [-1743, -1744];
/// The least a copy gets to answer, also at the end of the limit.
const LEAST: Duration = Duration::from_millis(100);

/// Asks every other copy at once: the one that holds the folder answers, further
/// starts that also gave up do not. Copies are found by the bundle identifier,
/// whatever their file is called.
pub(super) fn raise(identifier: &str, left: Duration) -> Answer {
    let others = others(identifier);
    let limit = left.max(LEAST);
    let start = Instant::now();
    let (tell, told) = mpsc::channel();
    for pid in others.iter().copied() {
        let tell = tell.clone();
        std::thread::spawn(move || tell.send(reopen(pid, limit)));
    }
    drop(tell);
    // The system keeps the limit of an event itself; this one is for a system that does not.
    while let Some(left) = (limit + LEAST).checked_sub(start.elapsed()) {
        match told.recv_timeout(left) {
            Ok(true) => return Answer::Shown,
            Ok(false) => {}
            Err(_) => break,
        }
    }
    // Every user has a folder of their own here, and the system lists only the apps of one session.
    let known = |pid| Other {
        age: age(pid),
        here: true,
    };
    no_answer(&others.into_iter().map(known).collect::<Vec<_>>())
}

/// The processes of the other copies. Asked by identifier: the list of all running
/// apps is a snapshot that only the main event loop renews.
pub(super) fn others(identifier: &str) -> Vec<i32> {
    let own = std::process::id().cast_signed();
    let identifier = NSString::from_str(identifier);
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&identifier)
        .iter()
        .map(|app| app.processIdentifier())
        .filter(|pid| *pid != own)
        .collect()
}

/// How long ago a process was started.
pub(super) fn age(pid: i32) -> Option<Duration> {
    // SAFETY: a plain structure of numbers, for which zero is a value.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    let place = (&raw mut info).cast();
    // SAFETY: `info` outlives the call and is `size` bytes long.
    let read = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, place, size) };
    if read != size {
        return None;
    }
    let started =
        Duration::from_secs(info.pbi_start_tvsec) + Duration::from_micros(info.pbi_start_tvusec);
    SystemTime::now().duration_since(UNIX_EPOCH + started).ok()
}

/// True when the copy handled the event, which needs an event loop that turns.
fn reopen(pid: i32, limit: Duration) -> bool {
    autoreleasepool(|_| {
        let target = NSAppleEventDescriptor::descriptorWithProcessIdentifier(pid);
        // SAFETY: the documented constructor; the codes are `FourCharCode`, the
        // return identifier an `SInt16` (-1: chosen by the system), the
        // transaction an `SInt32` (0: none).
        let event: Retained<NSAppleEventDescriptor> = unsafe {
            msg_send![
                NSAppleEventDescriptor::class(),
                appleEventWithEventClass: CORE_SUITE,
                eventID: REOPEN,
                targetDescriptor: &*target,
                returnID: -1i16,
                transactionID: 0i32,
            ]
        };
        let options = NSAppleEventSendOptions::WaitForReply
            | NSAppleEventSendOptions::NeverInteract
            | NSAppleEventSendOptions::from_bits_retain(NO_PROMPT);
        let handled = match event.sendEventWithOptions_timeout_error(options, limit.as_secs_f64()) {
            Ok(_) => true,
            // Whether it turns is unknown then: it is brought to the front and believed.
            Err(why) => CONSENT_ERRORS.contains(&why.code()),
        };
        handled
            && NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(
                |app| {
                    app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
                    true
                },
            )
    })
}

pub(super) fn german() -> bool {
    NSLocale::preferredLanguages()
        .firstObject()
        .is_some_and(|language| {
            let language = language.to_string();
            language == "de" || language.starts_with("de-")
        })
}
