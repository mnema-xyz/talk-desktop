//! One running copy per data folder. A second copy would share the server list,
//! the trust state, the cookie jars and the browser profiles of the first, show
//! every toast twice, listen for push-to-talk twice, and its start-up sweep of
//! unknown profile folders could delete the profile of a server the first copy
//! had just added. The guard is an operating-system lock on a file in the data
//! folder: it is released by the system when the process ends, however it ends,
//! and it is per folder, so an installed copy, a portable copy and a copy with
//! its own `MNEMA_DESKTOP_DATA_DIR` do not stand in each other's way.
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const LOCK_FILE: &str = "instance.lock";
/// Written by a copy that is about to start its own successor (an update: the
/// installer, the portable swap, the restart). The successor then waits for the
/// lock instead of taking a short wait for a plain second launch.
const RESTART_MARK: &str = "instance.restart";
const MARK_FRESH: Duration = Duration::from_secs(60);
/// How long the successor of an update waits for the old process to end.
pub const RESTART_WAIT: Duration = Duration::from_secs(10);
/// How long a plain second launch waits (two quick double clicks, a start right
/// behind a quit) before it hands over to the running copy.
pub const PLAIN_WAIT: Duration = Duration::from_millis(1500);
pub const STEP: Duration = Duration::from_millis(100);

/// Held for the life of the process, except between `hand_over` and `take_back`.
pub struct InstanceLock {
    dir: PathBuf,
    file: Mutex<Option<File>>,
}

pub enum Claim {
    /// This copy is the one running here.
    Held(InstanceLock),
    /// Another copy holds the folder.
    Taken,
    /// The lock could not be made (read-only folder, a file system without
    /// locks): the copy starts unguarded rather than not at all.
    Unavailable(String),
}

fn try_lock_file(dir: &Path) -> Result<Option<File>, String> {
    std::fs::create_dir_all(dir).map_err(|why| why.to_string())?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))
        .map_err(|why| why.to_string())?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(why)) => Err(why.to_string()),
    }
}

pub fn claim(dir: &Path) -> Claim {
    match try_lock_file(dir) {
        Ok(Some(file)) => Claim::Held(InstanceLock {
            dir: dir.to_path_buf(),
            file: Mutex::new(Some(file)),
        }),
        Ok(None) => Claim::Taken,
        Err(why) => Claim::Unavailable(why),
    }
}

/// `claim`, tried again every `step` for up to `limit` while another copy holds
/// the folder: the copy that ends (an update restarting, a quit) lets go within
/// moments.
pub fn claim_waiting(dir: &Path, limit: Duration, step: Duration) -> Claim {
    let start = Instant::now();
    loop {
        match claim(dir) {
            Claim::Taken if start.elapsed() < limit => std::thread::sleep(step),
            other => return other,
        }
    }
}

/// How long this start waits for the folder: an update restart waits for the
/// old process, a plain second launch only a moment.
pub fn wait_for(dir: &Path) -> Duration {
    let fresh = std::fs::metadata(dir.join(RESTART_MARK))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age < MARK_FRESH);
    if fresh { RESTART_WAIT } else { PLAIN_WAIT }
}

/// The new process has the folder: the mark has done its work.
pub fn clear_mark(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(RESTART_MARK));
}

impl InstanceLock {
    /// Before this process starts its own successor (the installer, the new
    /// program): leave a mark and let go of the folder, so that the new copy
    /// does not find it taken and give up.
    pub fn hand_over(&self) {
        let _ = std::fs::write(self.dir.join(RESTART_MARK), b"restart\n");
        if let Ok(mut file) = self.file.lock() {
            *file = None;
        }
    }

    /// The successor did not start (the installer failed): this copy goes on,
    /// so it takes the folder back.
    pub fn take_back(&self) {
        clear_mark(&self.dir);
        if let Ok(mut file) = self.file.lock()
            && file.is_none()
        {
            *file = try_lock_file(&self.dir).ok().flatten();
        }
    }
}

/// Brings the window of the copy that is already running to the front, so that
/// a second launch looks like a click on the running program. The window is
/// titled after the server in front, so it is found by the product name that
/// ends every title (or the bare title), among the windows of other processes.
#[cfg(windows)]
pub fn raise_running(bare: &str, product: &str) {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
    };
    struct Search {
        bare: String,
        suffix: String,
        found: HWND,
    }
    unsafe extern "system" fn visit(window: HWND, param: LPARAM) -> i32 {
        let search = unsafe { &mut *(param as *mut Search) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if pid == unsafe { GetCurrentProcessId() } || unsafe { IsWindowVisible(window) } == 0 {
            return 1;
        }
        let mut text = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
        let title = String::from_utf16_lossy(&text[..length.max(0) as usize]);
        if title == search.bare || title.ends_with(&search.suffix) {
            search.found = window;
            return 0;
        }
        1
    }
    let mut search = Search {
        bare: bare.to_owned(),
        suffix: format!("\u{2014} {product}"),
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(visit), &mut search as *mut Search as LPARAM);
        if search.found.is_null() {
            return;
        }
        if IsIconic(search.found) != 0 {
            ShowWindow(search.found, SW_RESTORE);
        }
        SetForegroundWindow(search.found);
    }
}

/// macOS: the Dock and Finder reactivate the running program themselves.
#[cfg(not(windows))]
pub fn raise_running(_bare: &str, _product: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mnema-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_second_copy_on_the_same_folder_is_refused_until_the_first_ends() {
        let dir = scratch("same");
        let first = claim(&dir);
        assert!(matches!(first, Claim::Held(_)));
        assert!(matches!(claim(&dir), Claim::Taken));
        drop(first);
        assert!(matches!(claim(&dir), Claim::Held(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_start_right_behind_the_end_of_the_old_copy_gets_the_folder() {
        let dir = scratch("behind");
        let first = claim(&dir);
        assert!(matches!(first, Claim::Held(_)));
        let letting_go = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let second = claim_waiting(&dir, Duration::from_secs(5), Duration::from_millis(20));
        assert!(
            matches!(second, Claim::Held(_)),
            "the wait ended when the lock was let go"
        );
        letting_go.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_stays_held_ends_the_wait_at_the_limit() {
        let dir = scratch("stays");
        let _first = claim(&dir);
        let start = Instant::now();
        let second = claim_waiting(&dir, Duration::from_millis(400), Duration::from_millis(20));
        assert!(matches!(second, Claim::Taken));
        let waited = start.elapsed();
        assert!(waited >= Duration::from_millis(400), "{waited:?}");
        assert!(waited < Duration::from_secs(5), "{waited:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_restart_leaves_a_mark_and_lets_go_and_failing_takes_the_folder_back() {
        let dir = scratch("restart");
        let Claim::Held(old) = claim(&dir) else {
            panic!("the first copy takes the folder");
        };
        assert_eq!(wait_for(&dir), PLAIN_WAIT, "no mark: a plain second launch");
        old.hand_over();
        assert_eq!(
            wait_for(&dir),
            RESTART_WAIT,
            "the successor waits for the old process"
        );
        let Claim::Held(new) = claim(&dir) else {
            panic!("the successor finds the folder free");
        };
        drop(new);
        clear_mark(&dir);
        assert_eq!(wait_for(&dir), PLAIN_WAIT);
        // The installer failed: the old copy goes on and holds the folder again.
        old.hand_over();
        old.take_back();
        assert!(matches!(claim(&dir), Claim::Taken));
        assert_eq!(wait_for(&dir), PLAIN_WAIT, "the mark is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_folder_is_another_copy() {
        let (a, b) = (scratch("a"), scratch("b"));
        let _first = claim(&a);
        assert!(matches!(claim(&b), Claim::Held(_)));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn a_folder_that_cannot_be_made_starts_unguarded() {
        let dir = scratch("blocked");
        std::fs::write(&dir, b"a file where the folder should be").unwrap();
        assert!(matches!(claim(&dir), Claim::Unavailable(_)));
        let _ = std::fs::remove_file(&dir);
    }
}
