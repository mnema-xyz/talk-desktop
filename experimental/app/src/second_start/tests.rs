//! Starts against a copy in a process of its own: running, killed, frozen, ending,
//! and several at once. The processes are this test program again.
use super::*;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};

const FOLDER: &str = "MNEMA_TEST_SECOND_START_FOLDER";
const ANSWER: &str = "MNEMA_TEST_SECOND_START_ANSWER";
/// Asks the system for the other copies, as the app does, under this identifier.
const IDENTIFIER: &str = "MNEMA_TEST_SECOND_START_IDENTIFIER";
/// What a slow, busy test machine adds to a limit.
const SLACK: Duration = Duration::from_secs(10);
/// How long a process may need to be up when many are started side by side.
const PATIENCE: Duration = Duration::from_secs(30);

/// No test by itself: what the processes below run. The answer of the running
/// copy is given, since these processes have no window; everything else is the
/// code of a real start.
#[test]
fn a_copy_in_a_process_of_its_own() {
    let Some(dir) = std::env::var_os(FOLDER).map(PathBuf::from) else {
        return;
    };
    let answer = std::env::var(ANSWER).unwrap_or_default();
    let identifier = std::env::var(IDENTIFIER).ok();
    if identifier.is_some() {
        become_an_app();
        println!("\nup");
    }
    let raise = |left: Duration| {
        if let Some(identifier) = &identifier {
            println!("\nasks");
            return ask(identifier, left);
        }
        if answer == "shown" {
            return Some(Answer::Shown);
        }
        std::thread::sleep(left.min(Duration::from_secs(1)));
        Some(Answer::Silent)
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

/// The question of the app itself. No window has the title that is looked for.
fn ask(identifier: &str, left: Duration) -> Option<Answer> {
    #[cfg(windows)]
    {
        win::raise(identifier, identifier, false, left)
    }
    #[cfg(target_os = "macos")]
    {
        mac::raise(identifier, left)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (identifier, left);
        None
    }
}

/// macOS lists a process among the running apps once it has said that it is one.
fn become_an_app() {
    #[cfg(target_os = "macos")]
    {
        #[repr(C)]
        struct ProcessSerialNumber(u32, u32);
        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" {
            fn TransformProcessType(process: *const ProcessSerialNumber, kind: u32) -> i32;
        }
        // `kCurrentProcess`; `kProcessTransformToUIElementApplication`: not in the Dock.
        // SAFETY: the number outlives the call.
        let register = || unsafe { TransformProcessType(&ProcessSerialNumber(0, 2), 4) };
        // The system may refuse for a moment while it registers many at once.
        let begin = Instant::now();
        loop {
            match register() {
                0 => break,
                error => assert!(begin.elapsed() < PATIENCE, "not registered: {error}"),
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

struct Copy {
    child: Child,
    lines: Receiver<String>,
    begin: Instant,
}

impl Copy {
    fn start(dir: &Path, answer: &str) -> Copy {
        let program = std::env::current_exe().unwrap();
        Copy::spawn(Command::new(program).env(FOLDER, dir).env(ANSWER, answer))
    }

    fn spawn(program: &mut Command) -> Copy {
        // Before the process, so that no wait of it can seem shorter than it was.
        let begin = Instant::now();
        let mut child = program
            .args(["--exact", "--nocapture"])
            .arg("second_start::tests::a_copy_in_a_process_of_its_own")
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
            begin,
        }
    }

    /// The first line that starts with one of `words`; none when the process ended
    /// without it or took too long.
    fn line(&self, words: &[&str], within: Duration) -> Option<String> {
        let begin = Instant::now();
        loop {
            let left = within.saturating_sub(begin.elapsed());
            match self.lines.recv_timeout(left) {
                Ok(line) if words.iter().any(|word| line.starts_with(word)) => return Some(line),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }

    fn runs(&self) -> bool {
        self.line(&["runs"], single_instance::PLAIN_WAIT + LIMIT + SLACK)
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
    assert_eq!(second.line(&["said: "], SLACK), None);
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
        let said = second.line(&["said: "], SLACK).expect("the person is told");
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
    let limit = single_instance::PLAIN_WAIT + LIMIT + SLACK;
    let first_word = second.line(&["runs", "said: "], limit);
    assert_eq!(first_word.as_deref(), Some("runs"));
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
    assert!(silent.line(&["said: "], SLACK).is_some());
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
        let running = copies.iter().filter(|c| c.line(&["runs"], SLACK).is_some());
        assert_eq!(running.count(), 1, "round {round}");
    }
}

/// This test program again as an app of its own: under a name that no other process
/// has, and on macOS in a bundle with an identifier.
struct Opening {
    folder: Folder,
    program: PathBuf,
    identifier: String,
}

impl Opening {
    fn new(round: usize) -> Opening {
        let folder = Folder::new(&format!("opening-{round}"));
        let identifier = format!("org.example.mnema-opening-{}-{round}", std::process::id());
        let contents = folder.0.join("Opening.app/Contents");
        let program = contents.join(format!("MacOS/{identifier}.exe"));
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        let this = std::env::current_exe().unwrap();
        std::fs::hard_link(&this, &program)
            .or_else(|_| std::fs::copy(&this, &program).map(|_| ()))
            .unwrap();
        let entries = [
            ("CFBundleIdentifier", identifier.clone()),
            ("CFBundleExecutable", format!("{identifier}.exe")),
            ("CFBundlePackageType", "APPL".to_owned()),
        ];
        let entries =
            entries.map(|(key, value)| format!("<key>{key}</key><string>{value}</string>"));
        let plist = format!(
            "<plist version=\"1.0\"><dict>{}</dict></plist>",
            entries.concat()
        );
        std::fs::write(contents.join("Info.plist"), plist).unwrap();
        Opening {
            folder,
            program,
            identifier,
        }
    }

    /// Several clicks while the first copy is still opening: it holds the folder and
    /// has no event loop yet. The second half of them comes when a start of the first
    /// half is asking already, so that one gives up while they are deciding, however
    /// fast the machine is. They are to end with a code and without a word; what else
    /// they did is the result.
    fn round(&self, clicks: usize) -> Vec<String> {
        let data = self.folder.0.join("data");
        let mut wrong = Vec::new();
        let mut copies: Vec<Copy> = Vec::new();
        for click in 0..clicks {
            let asks = ["asks", "runs"];
            if click == clicks / 2 && copies[1].line(&asks, PATIENCE).is_none() {
                wrong.push("the second start neither ran nor asked".to_owned());
            }
            let mut program = Command::new(&self.program);
            program.env(FOLDER, &data);
            let mut copy = Copy::spawn(program.env(IDENTIFIER, &self.identifier));
            if copy.line(&["up"], PATIENCE).is_none() {
                let state = copy.child.try_wait();
                wrong.push(format!("start {click} did not come up: {state:?}"));
            }
            copies.push(copy);
        }
        let limit = single_instance::PLAIN_WAIT + LIMIT + SLACK * 2;
        let ended = |copy: &mut Copy| copy.child.try_wait().unwrap();
        let begin = Instant::now();
        while copies.iter_mut().filter_map(ended).count() < clicks - 1 && begin.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(20));
        }
        let codes: Vec<ExitStatus> = copies.iter_mut().filter_map(ended).collect();
        if codes.len() != clicks - 1 {
            wrong.push(format!("{} of {clicks} starts ended", codes.len()));
        }
        let other = codes.iter().filter(|code| code.code() != Some(NOT_STARTED));
        wrong.extend(other.map(|code| format!("ended with {code}")));
        for copy in &mut copies {
            // The one that runs is ended too, so that every output is complete.
            let _ = copy.child.kill();
            wrong.extend(copy.line(&["said: "], SLACK));
        }
        wrong
    }
}

/// Somebody clicks again and again because nothing has opened yet. Several rounds run
/// side by side: the more a machine has to do, the more the starts get in each other's way.
#[test]
fn an_app_that_is_still_opening_is_never_called_stuck() {
    const ROUNDS: usize = 24;
    const SIDE_BY_SIDE: usize = 6;
    const CLICKS: usize = 6;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..SIDE_BY_SIDE {
            scope.spawn(|| {
                loop {
                    let round = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if round >= ROUNDS {
                        break;
                    }
                    let found = Opening::new(round).round(CLICKS);
                    if !found.is_empty() {
                        wrong.lock().unwrap().push((round, found));
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    let count = wrong.len();
    assert_eq!(count, 0, "of {ROUNDS} rounds: {wrong:#?}");
}

/// The copies of these ages (in seconds) of this person's, and of another user's.
fn others(here: &[Option<u64>], elsewhere: &[Option<u64>]) -> Vec<Other> {
    let known = |ages: &[Option<u64>], here| {
        let age = |seconds: &Option<u64>| seconds.map(Duration::from_secs);
        let copy = |seconds| Other {
            age: age(seconds),
            here,
        };
        ages.iter().map(copy).collect::<Vec<_>>()
    };
    let mut all = known(here, true);
    all.extend(known(elsewhere, false));
    all
}

#[test]
fn only_a_copy_that_is_known_to_be_old_is_called_stuck() {
    let verdict = |here: &[Option<u64>]| no_answer(&others(here, &[]), false);
    let old = YOUNG.as_secs();
    assert_eq!(verdict(&[Some(old)]), Some(Answer::Silent));
    assert_eq!(verdict(&[Some(old - 1)]), Some(Answer::Starting));
    // Beside further starts that also gave up, and ended while they were asked.
    assert_eq!(verdict(&[Some(1), None, Some(old)]), Some(Answer::Silent));
    assert_eq!(verdict(&[Some(1), None]), Some(Answer::Starting));
    // The age cannot be read, or the list of the system misses the copy.
    assert_eq!(verdict(&[None]), None);
    assert_eq!(verdict(&[]), None);
}

#[test]
fn a_question_that_teaches_nothing_changes_nothing() {
    let folder = Folder::new("list");
    let _first = claim(&folder.0);
    let after = |answers: &[Option<Answer>]| {
        let mut answers = answers.iter().copied();
        let raise = |_| answers.next().flatten();
        match meet(&folder.0, STEP, STEP / 4, raise) {
            Met::Answered(answer) => answer,
            Met::Free(_) => panic!("the folder is held"),
        }
    };
    let (starting, silent) = (Some(Answer::Starting), Some(Answer::Silent));
    assert_eq!(after(&[]), Answer::Starting, "never found");
    assert_eq!(after(&[starting, None]), Answer::Starting);
    assert_eq!(after(&[silent, None]), Answer::Silent);
    assert_eq!(after(&[None, starting, silent]), Answer::Silent);
    let starting = outcome(Met::Answered(Answer::Starting), |text| panic!("{text}"));
    assert!(matches!(starting, Err(NOT_STARTED)));
}

#[test]
fn nobody_is_told_to_end_the_copy_of_another_user() {
    // Windows may not tell the age of another user's process.
    for theirs in [None, Some(5), Some(5000)] {
        let verdict = |here: &[Option<u64>], shared| no_answer(&others(here, &[theirs]), shared);
        assert_eq!(verdict(&[], true), Some(Answer::Elsewhere));
        // Two quick clicks: a start of this person's that also gave up.
        assert_eq!(verdict(&[Some(1)], true), Some(Answer::Elsewhere));
        // This person's own copy is stuck.
        assert_eq!(verdict(&[Some(5000)], true), Some(Answer::Silent));
        // Installed copies have a folder for each user: the other one does not matter.
        assert_eq!(verdict(&[], false), None);
        assert_eq!(verdict(&[Some(1)], false), Some(Answer::Starting));
        assert_eq!(verdict(&[Some(5000)], false), Some(Answer::Silent));
    }
    let mut said = String::new();
    let ended = outcome(Met::Answered(Answer::Elsewhere), |text| said = text.into());
    assert!(matches!(ended, Err(NOT_STARTED)));
    assert_eq!(said, text::open_elsewhere(german()));
    for (german, advice) in [(false, "end it"), (true, "beende")] {
        assert!(text::not_answering(german).contains(advice));
        assert!(!text::open_elsewhere(german).contains(advice));
    }
}

#[cfg(windows)]
#[test]
fn a_copy_of_the_same_user_is_known_by_its_session_and_age() {
    let folder = Folder::new("session");
    let first = Copy::start(&folder.0, "");
    assert!(first.runs());
    let copies = win::copies();
    assert!(!copies.is_empty());
    for copy in copies {
        assert!(copy.here && copy.age.is_some_and(|age| age < Duration::from_secs(600)));
    }
}

/// A copy that is busy, or slow to start, may be in a call: ending it is the last advice.
#[test]
fn the_text_advises_to_wait_first_and_names_the_program_of_the_system_in_both_languages() {
    let (en, de) = if cfg!(windows) {
        ("in Task Manager", "im Task-Manager")
    } else if cfg!(target_os = "macos") {
        ("in Activity Monitor", "in der Aktivitätsanzeige")
    } else {
        ("in the system monitor", "in der Systemüberwachung")
    };
    let english = [
        "Mnema Desktop is already running but does not respond.",
        "Wait a moment and try again.",
        &format!("If that does not help, end it {en} and start it again."),
    ];
    let german = [
        "Mnema Desktop läuft schon, antwortet aber gerade nicht.",
        "Warte einen Moment und versuch es noch einmal.",
        &format!("Hilft das nicht, beende es {de} und starte es neu."),
    ];
    assert_eq!(text::not_answering(false), english.join(" "));
    assert_eq!(text::not_answering(true), german.join(" "));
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
    assert_eq!(raise(LIMIT), None, "nobody there");
    StandIn::run("/usr/bin/open", &["-g", "-n", &app.path()]);
    assert!(app.logged("ready"));
    let others = mac::others(&app.identifier);
    let &[pid] = &others[..] else {
        panic!("one stand-in: {others:?}");
    };
    assert!(mac::age(pid).is_some_and(|age| age < YOUNG));
    assert_eq!(raise(LIMIT), Some(Answer::Shown));
    assert!(app.logged("reopened"));
    StandIn::run("/bin/kill", &["-STOP", &pid.to_string()]);
    let begin = Instant::now();
    let limit = Duration::from_secs(1);
    assert_eq!(raise(limit), Some(Answer::Starting), "it is young");
    let took = begin.elapsed();
    // The system ends the wait for an answer up to 10 ms early.
    let early = Duration::from_millis(100);
    assert!(took + early >= limit && took < limit + SLACK, "{took:?}");
}
