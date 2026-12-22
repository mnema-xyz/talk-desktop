//! The de/en text of a start that finds a copy that does not answer. It names the
//! program of the system in which that copy can be ended.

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
            "Mnema Desktop läuft schon, antwortet aber nicht. Beende es {de} und starte es neu."
        )
    } else {
        format!(
            "Mnema Desktop is already running but does not respond. End it {en} and start it again."
        )
    }
}
