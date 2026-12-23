//! The de/en text of a start that finds a copy that does not answer. That copy may
//! only be busy, or slow to start, and may be in a call: waiting comes first, ending
//! it in the named program of the system last. A copy of another user of the computer
//! is only mentioned.

#[cfg(windows)]
const TOOL: [&str; 2] = ["in Task Manager", "im Task-Manager"];
#[cfg(target_os = "macos")]
const TOOL: [&str; 2] = ["in Activity Monitor", "in der Aktivitätsanzeige"];
#[cfg(not(any(windows, target_os = "macos")))]
const TOOL: [&str; 2] = ["in the system monitor", "in der Systemüberwachung"];

pub(super) fn not_answering(german: bool) -> String {
    let [en, de] = TOOL;
    if german {
        format!(
            "Mnema Desktop läuft schon, antwortet aber gerade nicht. Warte einen Moment und versuch es noch einmal. Hilft das nicht, beende es {de} und starte es neu."
        )
    } else {
        format!(
            "Mnema Desktop is already running but does not respond. Wait a moment and try again. If that does not help, end it {en} and start it again."
        )
    }
}

pub(super) fn open_elsewhere(german: bool) -> &'static str {
    if german {
        "Mnema Desktop ist schon für einen anderen Benutzer dieses Computers geöffnet."
    } else {
        "Mnema Desktop is already open for another user of this computer."
    }
}
