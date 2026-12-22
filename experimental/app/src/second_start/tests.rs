//! Starts against a copy in a process of its own: running, killed, frozen, ending,
//! and several at once. The processes are this test program again.
use super::*;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};

const FOLDER: &str = "MNEMA_TEST_SECOND_START_FOLDER";
const ANSWER: &str = "MNEMA_TEST_SECOND_START_ANSWER";
/// What a slow, busy test machine adds to a limit.
const SLACK: Duration = Duration::from_secs(10);

/// No test by itself: what the processes below run. The answer of the running
/// copy is given, since these processes have no window; everything else is the
/// code of a real start.
#[test]
fn a_copy_in_a_process_of_its_own() {
    let Some(dir) = std::env::var_os(FOLDER).map(PathBuf::from) else {
        return;
    };
    let answer = std::env::var(ANSWER).unwrap_or_default();
    let raise = |left: Duration| {
        if answer == "shown" {
            return Answer::Shown;
        }
        std::thread::sleep(left.min(Duration::from_secs(1)));
        Answer::Silent
    };
    match start(&dir, raise, |text| println!("\nsaid: {text}")) {
        Ok(lock) => {
            println!("\nruns");
            std::thread::sleep(Duration::from_secs(120));
            drop(lock);
        }
        Err(code) => std::process::exit(code),
    }
}

struct Copy {
    child: Child,
    lines: Receiver<String>,
    begin: Instant,
}

impl Copy {
    fn start(dir: &Path, answer: &str) -> Copy {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("second_start::tests::a_copy_in_a_process_of_its_own")
            .env(FOLDER, dir)
            .env(ANSWER, answer)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let (tell, lines) = channel();
        std::thread::spawn(move || {
            output
                .lines()
                .map_while(Result::ok)
                .try_for_each(|l| tell.send(l))
        });
        Copy {
            child,
            lines,
            begin: Instant::now(),
        }
    }

    /// The first line that starts with `what`; none when the process ended or took too long.
    fn line(&self, what: &str, within: Duration) -> Option<String> {
        let begin = Instant::now();
        while let Some(left) = within.checked_sub(begin.elapsed()) {
            match self.lines.recv_timeout(left) {
                Ok(line) if line.starts_with(what) => return Some(line),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    fn runs(&self) -> bool {
        self.line("runs", single_instance::PLAIN_WAIT + LIMIT + SLACK)
            .is_some()
    }

    /// How it ended, and how long it was there.
    fn ended(&mut self, within: Duration) -> (ExitStatus, Duration) {
        while self.begin.elapsed() < within {
            if let Some(status) = self.child.try_wait().unwrap() {
                return (status, self.begin.elapsed());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("still there after {within:?}");
    }

    /// Stops every thread of the process, as a hang does. Windows has no command
    /// for it: there the copy only keeps the folder and answers nothing.
    fn freeze(&self) {
        #[cfg(unix)]
        {
            let pid = self.child.id().to_string();
            let done = Command::new("/bin/kill").args(["-STOP", &pid]).status();
            assert!(done.unwrap().success());
        }
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let name = format!("mnema-second-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        Folder(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_killed_copy_leaves_the_folder_to_the_next_start() {
    let folder = Folder::new("killed");
    let first = Copy::start(&folder.0, "");
    assert!(first.runs());
    drop(first);
    assert!(Copy::start(&folder.0, "").runs());
}

#[test]
fn a_running_copy_comes_to_the_front_and_the_second_start_ends_well() {
    let folder = Folder::new("running");
    let first = Copy::start(&folder.0, "");
    assert!(first.runs());
    let mut second = Copy::start(&folder.0, "shown");
    let (status, _) = second.ended(single_instance::PLAIN_WAIT + SLACK);
    assert_eq!(status.code(), Some(0));
    assert_eq!(second.line("said: ", SLACK), None);
}

#[test]
fn a_frozen_copy_is_named_and_every_start_ends_within_seconds_with_a_code_of_its_own() {
    let folder = Folder::new("frozen");
    let first = Copy::start(&folder.0, "");
    assert!(first.runs());
    first.freeze();
    for _ in 0..2 {
        let mut second = Copy::start(&folder.0, "silent");
        let (status, _) = second.ended(single_instance::PLAIN_WAIT + LIMIT + SLACK);
        assert_eq!(status.code(), Some(NOT_STARTED));
        let said = second.line("said: ", SLACK).expect("the person is told");
        assert!(said.contains(&text::not_answering(german())), "{said}");
    }
    // Nothing here ended the other copy; once a person has, the next start runs.
    let mut first = first;
    assert!(first.child.try_wait().unwrap().is_none(), "left alone");
    drop(first);
    assert!(Copy::start(&folder.0, "silent").runs());
}

#[test]
fn a_copy_that_ends_while_it_is_asked_leaves_the_folder_to_this_start() {
    let folder = Folder::new("ending");
    let first = Copy::start(&folder.0, "");
    assert!(first.runs());
    let second = Copy::start(&folder.0, "silent");
    std::thread::sleep(single_instance::PLAIN_WAIT + Duration::from_millis(500));
    drop(first);
    assert!(second.runs());
    assert_eq!(second.line("said: ", Duration::ZERO), None);
}

#[test]
fn a_left_over_restart_mark_ends_in_a_window_or_in_words() {
    let folder = Folder::new("mark");
    let first = Copy::start(&folder.0, "");
    assert!(first.runs());
    std::fs::write(folder.0.join("instance.restart"), "restart\n").unwrap();
    let mut shown = Copy::start(&folder.0, "shown");
    let mut silent = Copy::start(&folder.0, "silent");
    let limit = single_instance::RESTART_WAIT + LIMIT + SLACK;
    let (status, took) = shown.ended(limit);
    assert_eq!(status.code(), Some(0));
    assert!(took >= single_instance::RESTART_WAIT, "{took:?}");
    let (status, _) = silent.ended(limit);
    assert_eq!(status.code(), Some(NOT_STARTED));
    assert!(silent.line("said: ", SLACK).is_some());
}

#[test]
fn of_eight_starts_at_once_exactly_one_runs() {
    for round in 0..3 {
        let folder = Folder::new(&format!("eight-{round}"));
        let mut copies: Vec<Copy> = (0..8).map(|_| Copy::start(&folder.0, "shown")).collect();
        let limit = single_instance::PLAIN_WAIT + SLACK;
        let begin = Instant::now();
        let over = |copies: &mut Vec<Copy>| {
            let ended = |c: &mut Copy| c.child.try_wait().unwrap().map(|s| s.code());
            copies.iter_mut().filter_map(ended).collect::<Vec<_>>()
        };
        while over(&mut copies).len() < 7 && begin.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(over(&mut copies), [Some(0); 7], "round {round}");
        let running = copies.iter().filter(|c| c.line("runs", SLACK).is_some());
        assert_eq!(running.count(), 1, "round {round}");
    }
}

#[test]
fn a_copy_that_was_just_started_is_not_called_stuck() {
    assert_eq!(no_answer(Some(Duration::from_secs(2))), Answer::Starting);
    assert_eq!(no_answer(Some(YOUNG)), Answer::Silent);
    assert_eq!(no_answer(None), Answer::Silent, "the age is not known");
    let starting = outcome(Met::Answered(Answer::Starting), |text| panic!("{text}"));
    assert!(matches!(starting, Err(NOT_STARTED)));
}

#[test]
fn the_text_names_the_program_of_the_system_in_both_languages() {
    let (english, german) = (text::not_answering(false), text::not_answering(true));
    assert!(
        english.starts_with("Mnema Desktop is already running but does not respond. End it in ")
    );
    assert!(english.ends_with(" and start it again."));
    assert!(german.starts_with("Mnema Desktop läuft schon, antwortet aber nicht. Beende es i"));
    assert!(german.ends_with(" und starte es neu."));
    if cfg!(windows) {
        assert!(english.contains("Task Manager") && german.contains("im Task-Manager"));
    }
    if cfg!(target_os = "macos") {
        assert!(
            english.contains("Activity Monitor") && german.contains("in der Aktivitätsanzeige")
        );
    }
}

/// A small app of the system's own making stands in for the running copy: it has
/// an event loop, its own identifier and an older name. Never the real app, which
/// shares its identifier with the copy installed on a developer's machine.
#[cfg(target_os = "macos")]
struct StandIn {
    folder: Folder,
    identifier: String,
}

#[cfg(target_os = "macos")]
impl StandIn {
    fn run(program: &str, args: &[&str]) {
        let done = Command::new(program).args(args).output().unwrap();
        assert!(done.status.success(), "{program}: {done:?}");
    }

    fn build() -> StandIn {
        let folder = Folder::new("app");
        std::fs::create_dir_all(&folder.0).unwrap();
        let identifier = format!("org.example.mnema-stand-in-{}", std::process::id());
        let app = StandIn { folder, identifier };
        let log = app.folder.0.join("log");
        let write = |word: &str| format!("do shell script \"echo {word} >> '{}'\"", log.display());
        let (ready, reopened) = (write("ready"), write("reopened"));
        let script = format!("on run\n{ready}\nend run\non reopen\n{reopened}\nend reopen");
        let (path, plist) = (app.path(), format!("{}/Contents/Info.plist", app.path()));
        let set = |key, kind, value| {
            StandIn::run("/usr/bin/plutil", &["-replace", key, kind, value, &plist]);
        };
        StandIn::run("/usr/bin/osacompile", &["-s", "-o", &path, "-e", &script]);
        set("CFBundleIdentifier", "-string", &app.identifier);
        // Not in the Dock.
        set("LSUIElement", "-bool", "true");
        StandIn::run("/usr/bin/codesign", &["--force", "--sign", "-", &path]);
        app
    }

    fn path(&self) -> String {
        format!("{}/Older Name.app", self.folder.0.display())
    }

    fn logged(&self, word: &str) -> bool {
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(20) {
            let log = std::fs::read_to_string(self.folder.0.join("log"));
            if log.is_ok_and(|text| text.contains(word)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

#[cfg(target_os = "macos")]
impl Drop for StandIn {
    fn drop(&mut self) {
        let args = ["-KILL", "-f", &self.path()];
        let _ = Command::new("/usr/bin/pkill").args(args).status();
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_running_app_of_another_name_is_asked_for_its_window_and_a_frozen_one_costs_the_limit() {
    let app = StandIn::build();
    let raise = |limit| mac::raise(&app.identifier, limit);
    assert_eq!(raise(LIMIT), Answer::Silent, "nobody there");
    StandIn::run("/usr/bin/open", &["-g", "-n", &app.path()]);
    assert!(app.logged("ready"));
    let others = mac::others(&app.identifier);
    let &[pid] = &others[..] else {
        panic!("one stand-in: {others:?}");
    };
    assert!(mac::age(pid).is_some_and(|age| age < YOUNG));
    assert_eq!(raise(LIMIT), Answer::Shown);
    assert!(app.logged("reopened"));
    StandIn::run("/bin/kill", &["-STOP", &pid.to_string()]);
    let begin = Instant::now();
    let limit = Duration::from_secs(1);
    assert_eq!(raise(limit), Answer::Starting, "it is young");
    let took = begin.elapsed();
    assert!(took >= limit && took < limit + SLACK, "{took:?}");
}
