//! One running copy per data folder. A second copy would share the server list,
//! the trust state, the cookie jars and the browser profiles of the first, show
//! every toast twice, listen for push-to-talk twice, and its start-up sweep of
//! unknown profile folders could delete the profile of a server the first copy
//! had just added. The guard is an operating-system lock on a file in the data
//! folder: it is released by the system when the process ends, however it ends,
//! and it is per folder, so an installed copy, a portable copy and a copy with
//! its own `MNEMA_DESKTOP_DATA_DIR` do not stand in each other's way.
use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

const LOCK_FILE: &str = "instance.lock";

/// Held for the life of the process.
pub struct InstanceLock {
    _file: File,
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

pub fn claim(dir: &Path) -> Claim {
    if let Err(why) = std::fs::create_dir_all(dir) {
        return Claim::Unavailable(why.to_string());
    }
    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))
    {
        Ok(file) => file,
        Err(why) => return Claim::Unavailable(why.to_string()),
    };
    match file.try_lock() {
        Ok(()) => Claim::Held(InstanceLock { _file: file }),
        Err(TryLockError::WouldBlock) => Claim::Taken,
        Err(TryLockError::Error(why)) => Claim::Unavailable(why.to_string()),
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
