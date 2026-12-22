//! The platform's own modal dialogs, for what the host itself has to say.
/// The name the host shows in its own dialogs.
pub(super) const APP_TITLE: &str = "Mnema Desktop";

#[derive(Clone, Copy)]
pub(super) enum Dialog {
    /// Something went wrong; one button.
    Error,
    /// A question; the default answer is no. Returns whether it was yes.
    Confirm,
    /// The same question about adding a server (its button says Add).
    Add,
}

/// Says that something went wrong in the platform's own error dialog, without
/// holding up the caller (the dialog waits for its button on a thread of its
/// own, never the one that runs the window).
pub(crate) fn show_error(text: &str) {
    let text = text.to_owned();
    std::thread::spawn(move || show_dialog(Dialog::Error, &text));
}

/// What a start says that gives up, right before its process ends. macOS shows
/// the dialog in a process of its own and does not wait for its button: a start
/// that gave up must not stand in the Dock and in Activity Monitor beside the
/// copy its text is about.
pub(crate) fn last_words(text: &str) {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;
        let shown = std::process::Command::new("/usr/bin/osascript")
            .args(osascript_args(Dialog::Error, text))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            // The system ends the process group of a program that exits.
            .process_group(0)
            .spawn();
        if shown.is_err() {
            eprintln!("Mnema Desktop: the dialog could not be shown.");
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        show_dialog(Dialog::Error, text);
    }
}

/// One question at a time: a link that asks while another question is open
/// is dropped, so a page that opens many windows cannot stack dialogs and
/// helper processes.
static QUESTION_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Question;

impl Question {
    fn ask() -> Option<Question> {
        (!QUESTION_OPEN.swap(true, std::sync::atomic::Ordering::AcqRel)).then_some(Question)
    }
}

impl Drop for Question {
    fn drop(&mut self) {
        QUESTION_OPEN.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// A modal dialog of the platform. `true` unless a question was answered no,
/// could not be asked, or was dropped because another question is open.
pub(super) fn show_dialog(kind: Dialog, text: &str) -> bool {
    let _turn = match kind {
        Dialog::Error => None,
        Dialog::Confirm | Dialog::Add => match Question::ask() {
            Some(turn) => Some(turn),
            None => return false,
        },
    };
    #[cfg(target_os = "windows")]
    {
        windows_dialog::show(kind, text)
    }
    #[cfg(target_os = "macos")]
    {
        // The text goes in as an argument of the script, never into its source.
        let status = std::process::Command::new("/usr/bin/osascript")
            .args(osascript_args(kind, text))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        match kind {
            Dialog::Error => true,
            Dialog::Confirm | Dialog::Add => status.is_ok_and(|s| s.success()),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (kind, text);
        false
    }
}

/// The argument vector of `osascript` for a dialog: the script lines, then the
/// text and the title as its `argv`. Cancel makes `osascript` fail. An error
/// offers "Copy", which puts the whole text on the clipboard: the text of a
/// macOS alert cannot be selected.
#[cfg(any(target_os = "macos", test))]
pub(super) fn osascript_args(kind: Dialog, text: &str) -> Vec<String> {
    let lines: &[&str] = match kind {
        Dialog::Error => &[
            "on run argv",
            "set answer to display alert (item 2 of argv) message (item 1 of argv) as critical buttons {\"Copy\", \"OK\"} default button \"OK\"",
            "if button returned of answer is \"Copy\" then set the clipboard to (item 1 of argv)",
            "end run",
        ],
        Dialog::Confirm => &[
            "on run argv",
            "display dialog (item 1 of argv) with title (item 2 of argv) buttons {\"Cancel\", \"Open\"} default button \"Cancel\" cancel button \"Cancel\" with icon caution",
            "end run",
        ],
        Dialog::Add => &[
            "on run argv",
            "display dialog (item 1 of argv) with title (item 2 of argv) buttons {\"Cancel\", \"Add\"} default button \"Cancel\" cancel button \"Cancel\" with icon caution",
            "end run",
        ],
    };
    lines
        .iter()
        .flat_map(|line| ["-e", line])
        .map(str::to_owned)
        .chain([text.to_owned(), APP_TITLE.to_owned()])
        .collect()
}

#[cfg(target_os = "windows")]
pub(super) mod windows_dialog {
    use super::{APP_TITLE, Dialog};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            hwnd: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            flags: u32,
        ) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> *mut std::ffi::c_void;
    }

    /// NUL-terminated UTF-16.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub(super) fn show(kind: Dialog, text: &str) -> bool {
        // MB_OK | MB_ICONERROR; MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2.
        let flags = match kind {
            Dialog::Error => 0x10,
            Dialog::Confirm | Dialog::Add => 0x124,
        };
        let (text, title) = (wide(text), wide(APP_TITLE));
        // SAFETY: both strings are NUL-terminated and live throughout the call.
        let answer =
            unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), flags) };
        match kind {
            Dialog::Error => true,
            Dialog::Confirm | Dialog::Add => answer == 6,
        }
    }

    pub(in crate::web_client) fn open(target: &str) {
        let (operation, target) = (wide("open"), wide(target));
        // SAFETY: the target is a bounded HTTPS URL without credentials or a mailto: address; no
        // executable arguments or command shell are supplied. Buffers stay live.
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
    }
}

#[cfg(test)]
mod question_tests {
    use super::*;

    #[test]
    fn only_one_question_is_open_at_a_time() {
        let first = Question::ask().expect("free");
        assert!(Question::ask().is_none(), "a second question is dropped");
        drop(first);
        assert!(
            Question::ask().is_some(),
            "free again once the first is answered"
        );
    }
}
