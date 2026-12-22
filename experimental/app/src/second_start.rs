//! What a start does when another copy holds the data folder: it has the running
//! copy show its window, or says that this copy does not answer. A stuck copy
//! (frozen, or without a window while it closes) must not make every later start
//! end without a word. The other copy is never ended from here: it may be in a
//! call, or busy for a moment only. Every question to it has a limit, so this
//! start decides within `LIMIT` after its wait for the folder.
//!
//! The folder and its lock are `single_instance`; this is what happens around it.
#[cfg(target_os = "macos")]
mod mac;
#[cfg(test)]
mod tests;
mod text;
#[cfg(windows)]
mod win;

use crate::single_instance::{self, Claim, InstanceLock, claim};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long the running copy has to show its window.
const LIMIT: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(200);
/// A copy this young may still be opening its window (WebView2 takes long on a
/// cold machine). Nobody is told to end it.
const YOUNG: Duration = Duration::from_secs(30);
/// The exit code of a start that neither runs nor brought up the running copy.
const NOT_STARTED: i32 = 1;

/// What the running copy did when it was asked for its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// It answered, and its window comes to the front.
    Shown,
    /// No window yet, but it was started only a moment ago.
    Starting,
    /// No window, or a window that does not answer.
    Silent,
    /// No copy of this person's that could be meant, but one of another user of the
    /// computer (a shared portable folder), whose window cannot be seen from here.
    Elsewhere,
}

/// Another copy of the program. Who it belongs to and since when it runs is all
/// that is known of one that does not answer.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
struct Other {
    age: Option<Duration>,
    /// It runs in the session of this start, so the person can see and end it.
    here: bool,
}

/// What it means that no copy answered. A copy of this person's that is old enough
/// to have a window is the stuck one. Younger ones may be starting, or further
/// starts that also gave up, so a copy of another user explains the held folder
/// better: nobody is told to end that one.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn no_answer(others: &[Other]) -> Answer {
    let old = |copy: &Other| copy.age.is_none_or(|age| age >= YOUNG);
    if others.iter().any(|copy| copy.here && old(copy)) {
        Answer::Silent
    } else if others.iter().any(|copy| !copy.here) {
        Answer::Elsewhere
    } else if others.is_empty() {
        Answer::Silent
    } else {
        Answer::Starting
    }
}

/// How the meeting with the running copy ended.
enum Met {
    /// The other copy ended meanwhile: this one runs.
    Free(InstanceLock),
    Answered(Answer),
}

/// Asks the running copy for its window until it answers or `limit` is over. The
/// copy may also end during that time (a slow quit), so the folder is tried again
/// after every question, and last of all before anything is said.
fn meet(
    dir: &Path,
    limit: Duration,
    step: Duration,
    mut raise: impl FnMut(Duration) -> Answer,
) -> Met {
    let start = Instant::now();
    loop {
        let answer = raise(limit.saturating_sub(start.elapsed()));
        if answer == Answer::Shown {
            return Met::Answered(answer);
        }
        if let Claim::Held(lock) = claim(dir) {
            return Met::Free(lock);
        }
        if start.elapsed() >= limit {
            return Met::Answered(answer);
        }
        std::thread::sleep(step);
    }
}

/// The folder for this copy, or the exit code to end with. `say` tells the person.
fn outcome(met: Met, say: impl FnOnce(&str)) -> Result<InstanceLock, i32> {
    let answer = match met {
        Met::Free(lock) => return Ok(lock),
        Met::Answered(answer) => answer,
    };
    match answer {
        Answer::Shown => {
            eprintln!("Mnema Desktop is already running with this data folder.");
            Err(0)
        }
        Answer::Starting => {
            eprintln!("Mnema Desktop is already starting with this data folder.");
            Err(NOT_STARTED)
        }
        Answer::Silent | Answer::Elsewhere => {
            let text = match answer {
                Answer::Elsewhere => text::open_elsewhere(german()).to_owned(),
                _ => text::not_answering(german()),
            };
            eprintln!("{text}");
            say(&text);
            Err(NOT_STARTED)
        }
    }
}

/// The start of a copy up to the folder: the lock (none when the folder cannot be
/// guarded), or the exit code to end with.
fn start(
    dir: &Path,
    raise: impl FnMut(Duration) -> Answer,
    say: impl FnOnce(&str),
) -> Result<Option<InstanceLock>, i32> {
    let wait = single_instance::wait_for(dir);
    let lock = match single_instance::claim_waiting(dir, wait, single_instance::STEP) {
        Claim::Held(lock) => lock,
        Claim::Taken => outcome(meet(dir, LIMIT, STEP, raise), say)?,
        Claim::Unavailable(why) => {
            eprintln!("Mnema Desktop: could not guard against a second copy ({why}).");
            return Ok(None);
        }
    };
    single_instance::clear_mark(dir);
    Ok(Some(lock))
}

/// Takes the data folder for this copy. While another one holds it, that one comes
/// to the front or the person is told, and this process ends here.
pub fn take_folder(app: &tauri::AppHandle, dir: &Path) -> Option<InstanceLock> {
    match start(dir, |left| raise(app, left), crate::web_client::last_words) {
        Ok(lock) => lock,
        Err(code) => std::process::exit(code),
    }
}

fn raise(app: &tauri::AppHandle, left: Duration) -> Answer {
    #[cfg(windows)]
    {
        let _ = app;
        win::raise(crate::web_shell::TITLE, crate::web_shell::PRODUCT, left)
    }
    #[cfg(target_os = "macos")]
    {
        mac::raise(&app.config().identifier, left)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, left);
        Answer::Silent
    }
}

/// The language of the system: no page is there yet to report the one it shows.
fn german() -> bool {
    #[cfg(windows)]
    {
        win::german()
    }
    #[cfg(target_os = "macos")]
    {
        mac::german()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}
