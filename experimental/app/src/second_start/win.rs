//! Windows: the window of the running copy is found by its title, asked whether it
//! answers, and brought to the front.
use super::{Answer, Other, no_answer};
use crate::ui_watch::hung_window::answers;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, FILETIME, GetLastError, HWND, INVALID_HANDLE_VALUE,
        LPARAM,
    },
    Globalization::GetUserDefaultUILanguage,
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
    },
};

/// Seconds from 1601 (`FILETIME`) to 1970.
const TO_UNIX: u64 = 11_644_473_600;

/// A window that does not answer is left alone: Windows marks it itself, and
/// nothing is sent to it that would wait for it.
pub(super) fn raise(bare: &str, product: &str, shared: bool, left: Duration) -> Option<Answer> {
    let start = Instant::now();
    for window in windows(bare, product) {
        let left = left.saturating_sub(start.elapsed());
        if !answers(window, left.max(Duration::from_millis(50))) {
            continue;
        }
        let window = window as HWND;
        // SAFETY: a stale handle only makes the calls fail.
        unsafe {
            if IsIconic(window) != 0 {
                // Not `ShowWindow`, which waits for the window's program.
                ShowWindowAsync(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        return Some(Answer::Shown);
    }
    no_answer(&copies(), shared)
}

struct Search {
    bare: String,
    suffix: String,
    found: Vec<usize>,
}

/// The visible windows of other processes that carry the program's title. The
/// window is titled after the server in front, so it is known by the product name
/// that ends every title (or by the bare title).
fn windows(bare: &str, product: &str) -> Vec<usize> {
    let mut search = Search {
        bare: bare.to_owned(),
        suffix: format!("\u{2014} {product}"),
        found: Vec::new(),
    };
    // SAFETY: `search` outlives the enumeration, which runs on this thread.
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
    search.found
}

unsafe extern "system" fn visit(window: HWND, param: LPARAM) -> i32 {
    // SAFETY: `param` is the `Search` of `windows`, borrowed by nobody else meanwhile.
    let search = unsafe { &mut *(param as *mut Search) };
    let mut pid = 0u32;
    // SAFETY: `pid` outlives the call; a stale handle only makes the calls fail.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    if pid == unsafe { GetCurrentProcessId() } || unsafe { IsWindowVisible(window) } == 0 {
        return 1;
    }
    let title = text(|buffer, length| unsafe { GetWindowTextW(window, buffer, length) });
    // The stand-in that Windows puts over a window that hangs answers for it.
    let stand_in = || text(|buffer, length| unsafe { GetClassNameW(window, buffer, length) });
    if (title == search.bare || title.ends_with(&search.suffix)) && stand_in() != "Ghost" {
        search.found.push(window as usize);
    }
    1
}

fn text(read: impl FnOnce(*mut u16, i32) -> i32) -> String {
    let mut buffer = [0u16; 512];
    let length = read(buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

/// The other processes of this program's file, of every user.
pub(super) fn copies() -> Vec<Other> {
    let exe = std::env::current_exe().ok();
    let name = exe.as_deref().and_then(|path| path.file_name());
    let Some(name) = name.map(|name| name.to_string_lossy().to_lowercase()) else {
        return Vec::new();
    };
    let known = |pid| {
        let age = age(pid);
        here(pid, age.is_some()).map(|here| Other { age, here })
    };
    processes(&name).into_iter().filter_map(known).collect()
}

/// Whether a process runs in the session of this one; none when it is gone.
/// Windows does not tell a normal user the session of another user's process, so a
/// refusal is an answer too. A copy of this user's that runs as administrator may
/// be refused as well, but still tells its age (`aged`).
fn here(pid: u32, aged: bool) -> Option<bool> {
    let (mut own, mut other) = (0u32, 0u32);
    // SAFETY: both numbers outlive the calls.
    unsafe {
        if ProcessIdToSessionId(pid, &mut other) == 0 {
            return (GetLastError() == ERROR_ACCESS_DENIED).then_some(aged);
        }
        let known = ProcessIdToSessionId(GetCurrentProcessId(), &mut own) != 0;
        Some(!known || own == other)
    }
}

fn processes(name: &str) -> Vec<u32> {
    let mut found = Vec::new();
    // SAFETY: the entry carries its own size and outlives the calls; the handle is closed once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let length = entry.szExeFile.iter().position(|c| *c == 0);
            let file = String::from_utf16_lossy(&entry.szExeFile[..length.unwrap_or(0)]);
            if entry.th32ProcessID != GetCurrentProcessId() && file.to_lowercase() == name {
                found.push(entry.th32ProcessID);
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

fn age(pid: u32) -> Option<Duration> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the four times outlive the call; the handle is closed once.
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let read = GetProcessTimes(process, created, exited, kernel, user);
        CloseHandle(process);
        read
    };
    if read == 0 {
        return None;
    }
    // Steps of 100 ns.
    let created = u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime);
    let since_1970 = Duration::from_nanos((created % 10_000_000) * 100)
        + Duration::from_secs((created / 10_000_000).checked_sub(TO_UNIX)?);
    SystemTime::now()
        .duration_since(UNIX_EPOCH + since_1970)
        .ok()
}

pub(super) fn german() -> bool {
    const LANG_GERMAN: u16 = 0x07;
    // The low ten bits are the language, the others the country.
    // SAFETY: takes and changes nothing.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == LANG_GERMAN }
}
