//! macOS: the running copy is asked with the event the Dock sends when its icon is
//! clicked ("reopen"), which also brings back a window that was closed. A second
//! copy from another place (a new disk image beside an app that was updated under
//! its old name) is a program of its own to the system, so nothing else does this.
use super::{Answer, Other, no_answer};
use objc2::{ClassType, msg_send, rc::Retained, rc::autoreleasepool};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventSendOptions, NSLocale, NSString};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CORE_SUITE: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");
/// `kAEDoNotPromptForUserConsent`: this event needs no consent. Should a system
/// want one after all, it answers with one of the two errors below, not with a
/// question of its own.
const NO_PROMPT: usize = 0x0002_0000;
const CONSENT_ERRORS: [isize; 2] = [-1743, -1744];
/// `errAETimeout`: the copy got the event and let its turn pass.
const TIMEOUT: isize = -1712;
/// What a copy gets to answer in one turn: the oldest, and each of the others.
const TURN: Duration = Duration::from_secs(1);
const LEAST: Duration = Duration::from_millis(100);

/// Asks the other copies, found by the bundle identifier, whatever their file is
/// called. The oldest is the likeliest to hold the folder and gets the most time;
/// further starts that wait for it themselves do not answer.
///
/// One after the other, on a thread that is joined: the first Apple events of a
/// process crash in the system when several threads send them at the same time.
pub(super) fn raise(identifier: &str, left: Duration) -> Option<Answer> {
    let mut others = others(identifier);
    others.sort_by_key(|pid| std::cmp::Reverse(age(*pid)));
    let turns = std::iter::once(left.clamp(LEAST, TURN)).chain(std::iter::repeat(LEAST));
    let ask = move || {
        let mut unanswered = Vec::new();
        for (pid, turn) in others.into_iter().zip(turns) {
            match reopen(pid, turn) {
                Reply::Handled => return None,
                Reply::Late => unanswered.push(pid),
                Reply::Unknown => {}
            }
        }
        Some(unanswered)
    };
    let Some(unanswered) = std::thread::spawn(ask).join().ok()? else {
        return Some(Answer::Shown);
    };
    // The age is read after the question: a copy that ended meanwhile has none.
    let asked = |pid| Other {
        age: age(pid),
        here: true,
    };
    // Every user has a folder of their own here, and the system lists only the apps of one session.
    no_answer(
        &unanswered.into_iter().map(asked).collect::<Vec<_>>(),
        false,
    )
}

/// What became of the event in one copy.
enum Reply {
    /// Its event loop turns.
    Handled,
    /// It did not answer in its turn.
    Late,
    /// The event did not reach it: it has just ended, or is not that far yet.
    Unknown,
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

fn reopen(pid: i32, limit: Duration) -> Reply {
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
        match event.sendEventWithOptions_timeout_error(options, limit.as_secs_f64()) {
            Err(why) if why.code() == TIMEOUT => return Reply::Late,
            // Whether it turns is unknown then: it is brought to the front and believed.
            Err(why) if !CONSENT_ERRORS.contains(&why.code()) => return Reply::Unknown,
            _ => {}
        }
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
            return Reply::Unknown;
        };
        app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
        Reply::Handled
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
