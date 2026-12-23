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

/// What is known of the running copy after it was asked for its window. A question
/// may also teach nothing: the list of the system can miss a copy, and the age of one
/// that is just ending cannot be read. That is no answer at all, never "stuck".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// It answered, and its window comes to the front.
    Shown,
    /// It may still be opening.
    Starting,
    /// It is old enough to have a window, was asked, and did not answer.
    Silent,
    /// A copy of another user of the computer holds a shared folder. Its window cannot
    /// be seen from here.
    Elsewhere,
}

/// Another copy of the program that was asked and did not answer.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
struct Other {
    /// None when it cannot be read.
    age: Option<Duration>,
    /// It runs in the session of this start, so the person can see and end it.
    here: bool,
}

/// What it means that no copy answered; none when that cannot be told. Only a copy of
/// this person's that is known to be old is stuck. Younger ones may be opening, or be
/// further starts that also gave up, so in a folder that users can share (`shared`) a
/// copy of another user explains better who holds it: nobody is told to end that one.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn no_answer(others: &[Other], shared: bool) -> Option<Answer> {
    let here = others.iter().filter(|copy| copy.here);
    let oldest = here.filter_map(|copy| copy.age).max();
    if oldest.is_some_and(|age| age >= YOUNG) {
        Some(Answer::Silent)
    } else if shared && others.iter().any(|copy| !copy.here) {
        Some(Answer::Elsewhere)
    } else {
        oldest.map(|_| Answer::Starting)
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
/// after every question, and last of all before anything is said. Until a question
/// taught more, the copy counts as opening.
fn meet(
    dir: &Path,
    limit: Duration,
    step: Duration,
    mut raise: impl FnMut(Duration) -> Option<Answer>,
) -> Met {
    let start = Instant::now();
    let mut known = Answer::Starting;
    loop {
        known = raise(limit.saturating_sub(start.elapsed())).unwrap_or(known);
        if known == Answer::Shown {
            return Met::Answered(known);
        }
        if let Claim::Held(lock) = claim(dir) {
            return Met::Free(lock);
        }
        if start.elapsed() >= limit {
            return Met::Answered(known);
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
            eprintln!("Mnema Desktop has this data folder open and may still be starting.");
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
    raise: impl FnMut(Duration) -> Option<Answer>,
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

fn raise(app: &tauri::AppHandle, left: Duration) -> Option<Answer> {
    #[cfg(windows)]
    {
        let _ = app;
        // An installed copy keeps its data in the profile, a portable one beside itself,
        // where another user can open it too.
        let shared = crate::native_updates::is_portable();
        let (bare, product) = (crate::web_shell::TITLE, crate::web_shell::PRODUCT);
        win::raise(bare, product, shared, left)
    }
    #[cfg(target_os = "macos")]
    {
        mac::raise(&app.config().identifier, left)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, left);
        None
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
