use std::sync::{Arc, atomic::AtomicBool};

use super::*;

const SESSION: &str = "11111111-2222-3333-4444-555555555555";
const FAST: Waits = Waits {
    ask: Duration::from_millis(600),
    open: Duration::from_millis(600),
    poll: Duration::from_millis(5),
    lifetime: Duration::from_secs(25),
};

fn id(number: u32) -> String {
    format!("00000000-0000-0000-0000-{number:012}")
}

fn session(provider: Provider) -> SessionKey {
    SessionKey {
        provider,
        session_id: SessionId::new(SESSION).unwrap(),
    }
}

fn bridge() -> (tempfile::TempDir, VsCodeBridge) {
    let home = tempfile::tempdir().unwrap();
    let mut bridge = VsCodeBridge::open(&home.path().join("bridge")).unwrap();
    bridge.waits = FAST;
    (home, bridge)
}

fn record(number: u32, folders: &[&str]) -> Value {
    json!({
        "version": 1, "window": id(number), "pid": 1, "scheme": "vscode", "workspaceFile": null,
        "folders": folders, "providers": ["claude", "codex"], "codexTabs": [],
    })
}

fn publish(bridge: &VsCodeBridge, number: u32, record: &Value) {
    fs::write(bridge.record(&id(number)), record.to_string()).unwrap();
}

/// Plays windows on a thread: `answer` gets the window's number, the message kind and its
/// content and says what to reply. Stops when dropped.
struct Windows {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<Vec<(u32, String, Value)>>>,
}

impl Windows {
    fn play(
        bridge: &VsCodeBridge,
        answer: impl Fn(u32, &str, &Value) -> Option<Value> + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (flag, folder) = (Arc::clone(&stop), bridge.folder.clone());
        let thread = thread::spawn(move || {
            let mut taken = Vec::new();
            while !flag.load(Ordering::Acquire) {
                for entry in fs::read_dir(folder.join(REQUESTS)).unwrap().flatten() {
                    let name = entry.file_name().into_string().unwrap();
                    let fields: Vec<_> = name.split('.').collect();
                    let &[_, window, kind, "json"] = fields.as_slice() else {
                        continue;
                    };
                    let Some(content) = read_json(&entry.path()) else {
                        continue;
                    };
                    let number: u32 = window[24..].parse().unwrap();
                    let Some(mut reply) = answer(number, kind, &content) else {
                        continue;
                    };
                    let _ = fs::remove_file(entry.path());
                    for field in ["version", "request", "window"] {
                        if reply[field].is_null() {
                            reply[field] = content[field].clone();
                        }
                    }
                    let path = folder.join(REPLIES).join(&name);
                    fs::write(path.with_extension("tmp"), reply.to_string()).unwrap();
                    fs::rename(path.with_extension("tmp"), path).unwrap();
                    taken.push((number, kind.to_owned(), content));
                }
                thread::sleep(Duration::from_millis(2));
            }
            taken
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    fn taken(mut self) -> Vec<(u32, String, Value)> {
        self.stop.store(true, Ordering::Release);
        self.thread.take().unwrap().join().unwrap()
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn ready(held: bool) -> Option<Value> {
    Some(json!({ "state": "ready", "held": held }))
}

fn refused(reason: &str) -> Option<Value> {
    Some(json!({ "state": "refused", "reason": reason }))
}

fn files(bridge: &VsCodeBridge, side: &str) -> usize {
    fs::read_dir(bridge.folder.join(side)).unwrap().count()
}

#[test]
fn only_the_window_that_runs_the_conversation_is_told_to_open_it() {
    let (_home, bridge) = bridge();
    for number in 1..=3 {
        publish(&bridge, number, &record(number, &[r"C:\work\one"]));
    }
    let windows = Windows::play(&bridge, |number, kind, _| match kind {
        "ask" => ready(number == 2),
        _ => Some(json!({ "state": "opened" })),
    });
    let proven = bridge
        .candidates(&session(Provider::Claude), None)
        .unwrap()
        .ask()
        .unwrap();
    assert_eq!(proven.window().id, id(2));
    assert_eq!(proven.open(), Ok(()));

    let taken = windows.taken();
    let went: Vec<u32> = taken
        .iter()
        .filter(|(_, kind, _)| kind == "go")
        .map(|(number, ..)| *number)
        .collect();
    assert_eq!(went, [2]);
    let ask = &taken[0].2;
    assert_eq!(ask["action"], "show");
    assert_eq!(ask["provider"], "claude");
    assert_eq!(ask["session"], SESSION);
    assert!(is_id(ask["request"].as_str().unwrap()));
    assert_eq!(files(&bridge, REQUESTS) + files(&bridge, REPLIES), 0);
}

#[test]
fn any_doubt_opens_nothing() {
    let ask = |answers: &'static [&'static str]| {
        let (_home, bridge) = bridge();
        for number in 1..=answers.len() as u32 {
            publish(&bridge, number, &record(number, &[r"C:\work"]));
        }
        let _windows = Windows::play(&bridge, |number, _, _| match answers[number as usize - 1] {
            "held" => ready(true),
            "ready" => ready(false),
            "silent" => None,
            reason => refused(reason),
        });
        bridge
            .candidates(&session(Provider::Claude), Some(r"C:\work"))
            .unwrap()
            .ask()
            .map(|proven| proven.window().id.clone())
    };
    assert_eq!(ask(&["ready", "notFound"]), Ok(id(1)));
    assert_eq!(ask(&["silent", "held"]), Ok(id(2)));
    assert_eq!(ask(&["ready", "ready"]), Err(ShowError::Ambiguous));
    assert_eq!(ask(&["held", "held"]), Err(ShowError::Ambiguous));
    assert_eq!(ask(&["ready", "elsewhere"]), Err(ShowError::Elsewhere));
    assert_eq!(ask(&["ready", "silent"]), Err(ShowError::NoAnswer));
    assert_eq!(ask(&["ready", "unverified"]), Err(ShowError::NoAnswer));
    assert_eq!(ask(&["ready", "nonsense"]), Err(ShowError::NoAnswer));
    assert_eq!(ask(&["notFound", "noExtension"]), Err(ShowError::NotFound));
    assert_eq!(ask(&["notRunning", "held"]), Ok(id(2)));
    assert_eq!(ask(&["notRunning"; 2]), Err(ShowError::NotRunning));
    assert_eq!(ask(&["notRunning", "elsewhere"]), Err(ShowError::Elsewhere));
    assert_eq!(ask(&["notRunning", "silent"]), Err(ShowError::NoAnswer));
}

#[test]
fn a_conversation_is_gone_only_when_its_own_project_was_searched() {
    let ask = |folders: &[&str], workspace| {
        let (_home, bridge) = bridge();
        publish(&bridge, 1, &record(1, &[r"D:\other"]));
        publish(&bridge, 2, &record(2, folders));
        let _windows = Windows::play(&bridge, |_, _, _| refused("notFound"));
        bridge
            .candidates(&session(Provider::Claude), Some(workspace))
            .unwrap()
            .ask()
            .map(|proven| proven.window().id.clone())
    };
    let work = r"\\?\C:\Work\";
    assert_eq!(ask(&["c:/work"], work), Err(ShowError::NotFound));
    assert_eq!(ask(&[r"C:\else"], work), Err(ShowError::NoWindow));
    // A window looks in its first folder only, and in no folder above or below it.
    assert_eq!(
        ask(&[r"C:\else", r"C:\work"], work),
        Err(ShowError::NoWindow)
    );
    assert_eq!(ask(&[r"C:\work"], r"C:\work\app"), Err(ShowError::NoWindow));
}

#[test]
fn a_record_left_by_an_ended_window_is_in_the_way_at_most_once() {
    let (_home, bridge) = bridge();
    publish(&bridge, 1, &record(1, &[r"C:\work"]));
    publish(&bridge, 2, &record(2, &[r"C:\work"]));
    let _windows = Windows::play(&bridge, |number, _, _| match number {
        1 => ready(false),
        _ => None,
    });
    let ask = || {
        bridge
            .candidates(&session(Provider::Claude), None)
            .unwrap()
            .ask()
            .map(|proven| proven.window().id.clone())
    };
    assert_eq!(ask(), Err(ShowError::NoAnswer));
    assert_eq!(files(&bridge, REQUESTS), 0);
    assert_eq!(ask(), Ok(id(1)));
}

#[test]
fn a_record_another_window_removed_leaves_no_doubt() {
    let (_home, bridge) = bridge();
    publish(&bridge, 1, &record(1, &[r"C:\work"]));
    publish(&bridge, 2, &record(2, &[r"C:\work"]));
    // As in the extension: a window that is asked first removes the records of ended ones.
    let ended = bridge.record(&id(2));
    let _windows = Windows::play(&bridge, move |number, _, _| {
        if number != 1 {
            return None;
        }
        let _ = fs::remove_file(&ended);
        ready(false)
    });
    let proven = bridge
        .candidates(&session(Provider::Claude), None)
        .unwrap()
        .ask()
        .unwrap();
    assert_eq!(proven.window().id, id(1));
}

#[test]
fn forged_and_repeated_answers_do_not_count() {
    for forged in [
        json!({ "state": "ready", "held": true, "request": id(9) }),
        json!({ "state": "ready", "held": true, "window": id(9) }),
        json!({ "state": "ready", "held": true, "version": 2 }),
        json!({ "state": "ready", "held": "yes" }),
        json!({ "state": "ready", "held": true, "padding": "x".repeat(20_000) }),
    ] {
        let (_home, bridge) = bridge();
        publish(&bridge, 1, &record(1, &[r"C:\work"]));
        let _windows = Windows::play(&bridge, move |_, _, _| Some(forged.clone()));
        let asked = bridge
            .candidates(&session(Provider::Claude), None)
            .unwrap()
            .ask();
        assert_eq!(asked.unwrap_err(), ShowError::NoAnswer);
    }
}

#[test]
fn an_answer_to_the_question_is_no_proof_of_opening() {
    let open = |answer: Option<Value>| {
        let (_home, bridge) = bridge();
        publish(&bridge, 1, &record(1, &[r"C:\work"]));
        let _windows = Windows::play(&bridge, move |_, kind, _| match kind {
            "ask" => ready(false),
            _ => answer.clone(),
        });
        let proven = bridge
            .candidates(&session(Provider::Claude), None)
            .unwrap()
            .ask()
            .unwrap();
        let outcome = proven.open();
        assert_eq!(files(&bridge, REQUESTS), 0);
        outcome
    };
    assert_eq!(open(ready(true)), Err(ShowError::NotOpened));
    assert_eq!(open(refused("notFocused")), Err(ShowError::NotFocused));
    assert_eq!(open(refused("notOpened")), Err(ShowError::NotOpened));
    // VS Code may still be asking the user whether the link may be opened.
    assert_eq!(open(None), Err(ShowError::NotOpened));
}

#[test]
fn damaged_records_are_no_windows() {
    let (_home, bridge) = bridge();
    let claude = session(Provider::Claude);
    let reason = || bridge.candidates(&claude, None).err();
    assert_eq!(reason(), Some(ShowError::NoBridge));

    let mut foreign = record(1, &[r"C:\work"]);
    foreign["scheme"] = "cursor".into();
    let mut renamed = record(2, &[r"C:\work"]);
    renamed["window"] = id(7).into();
    let mut crowded = record(3, &[r"C:\work"]);
    crowded["folders"] = vec![r"C:\work"; MAX_FOLDERS + 1].into();
    let mut large = record(4, &[r"C:\work"]);
    large["padding"] = "x".repeat(20_000).into();
    for (number, record) in (1..).zip([foreign, renamed, crowded, large, json!([]), json!(null)]) {
        publish(&bridge, number, &record);
    }
    fs::write(bridge.folder.join(WINDOWS).join("notes.json"), "{}").unwrap();
    fs::write(bridge.record(&id(8)), "{ not json").unwrap();
    assert_eq!(reason(), Some(ShowError::NoBridge));

    // A window without a project or without the provider is open but cannot be the one.
    publish(&bridge, 1, &record(1, &[]));
    let mut bare = record(2, &[r"C:\work"]);
    bare["providers"] = json!(["codex"]);
    publish(&bridge, 2, &bare);
    assert_eq!(reason(), Some(ShowError::NoWindow));

    let odd = SessionKey {
        provider: Provider::Claude,
        session_id: SessionId::new("../../x").unwrap(),
    };
    assert_eq!(
        bridge.candidates(&odd, None).err(),
        Some(ShowError::Unsupported)
    );
}

#[test]
fn codex_is_looked_for_in_its_tab_first_and_then_in_the_nearest_project() {
    let (_home, bridge) = bridge();
    publish(&bridge, 1, &record(1, &[r"C:\Work"]));
    publish(&bridge, 2, &record(2, &[r"D:\other", r"c:\work\App\"]));
    publish(&bridge, 3, &record(3, &[r"C:\work\application"]));
    let found = |workspace| {
        let candidates = bridge.candidates(&session(Provider::Codex), workspace);
        candidates.map(|found| {
            let mut ids: Vec<_> = found.windows.into_iter().map(|window| window.id).collect();
            ids.sort();
            ids
        })
    };
    assert_eq!(found(Some(r"\\?\C:\work\app\src")), Ok(vec![id(2)]));
    assert_eq!(found(Some("c:/work/else")), Ok(vec![id(1)]));
    assert_eq!(found(Some(r"C:\workshop")), Err(ShowError::NoWindow));
    assert_eq!(found(None), Err(ShowError::NoWindow));

    // Two windows with the same project are both asked, and two answers are one too many.
    publish(&bridge, 4, &record(4, &["C:/work/app"]));
    assert_eq!(found(Some(r"C:\work\app")), Ok(vec![id(2), id(4)]));

    let mut showing = record(3, &[r"C:\work\application"]);
    showing["codexTabs"] = json!([SESSION]);
    publish(&bridge, 3, &showing);
    assert_eq!(found(Some(r"C:\work\app")), Ok(vec![id(3)]));
}

#[test]
fn two_clicks_at_once_do_not_mix_their_answers() {
    let (_home, bridge) = bridge();
    publish(&bridge, 1, &record(1, &[r"C:\work"]));
    publish(&bridge, 2, &record(2, &[r"C:\work"]));
    // Window 1 has the first conversation, window 2 the second.
    let other = id(77);
    let theirs = other.clone();
    let _windows = Windows::play(&bridge, move |number, _, content| {
        let second = content["session"] == theirs.as_str();
        if (number == 2) == second {
            ready(true)
        } else {
            refused("notFound")
        }
    });
    let ask = |id: &str| {
        let key = SessionKey {
            provider: Provider::Claude,
            session_id: SessionId::new(id).unwrap(),
        };
        let proven = bridge.candidates(&key, None).unwrap().ask();
        proven.map(|proven| proven.window().id.clone())
    };
    thread::scope(|scope| {
        let first = scope.spawn(|| ask(SESSION));
        let second = scope.spawn(|| ask(&other));
        assert_eq!(first.join().unwrap(), Ok(id(1)));
        assert_eq!(second.join().unwrap(), Ok(id(2)));
    });
}

fn claude(number: u32) -> SessionKey {
    SessionKey {
        provider: Provider::Claude,
        session_id: SessionId::new(&id(number)).unwrap(),
    }
}

fn names(titles: &[(SessionKey, SessionTitle)]) -> Vec<(&str, &str)> {
    titles
        .iter()
        .map(|(key, title)| (key.session_id.as_str(), title.as_str()))
        .collect()
}

#[test]
fn titles_come_from_one_window_and_only_for_the_sessions_asked_about() {
    let (_home, bridge) = bridge();
    publish(&bridge, 1, &record(1, &[r"C:\work\one"]));
    publish(&bridge, 2, &record(2, &[r"C:\work\two"]));
    let windows = Windows::play(&bridge, |_, _, _| {
        Some(json!({ "state": "titles", "titles": [
            { "session": id(11), "title": "  Fix\nthe login " },
            { "session": id(12), "title": "" },
            { "session": id(13), "title": 7 },
            { "session": id(99), "title": "Never asked about" },
        ] }))
    });
    let codex = SessionKey {
        provider: Provider::Codex,
        session_id: SessionId::new(&id(14)).unwrap(),
    };
    let odd = SessionKey {
        provider: Provider::Claude,
        session_id: SessionId::new("..\\x").unwrap(),
    };
    let titles = bridge.claude_titles(&[claude(11), claude(12), claude(13), codex, odd]);
    assert_eq!(names(&titles), [(id(11).as_str(), "Fix the login")]);

    let taken = windows.taken();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].2["action"], "titles");
    assert_eq!(taken[0].2["sessions"], json!([id(11), id(12), id(13)]));
    assert_eq!(files(&bridge, REQUESTS) + files(&bridge, REPLIES), 0);
}

#[test]
fn a_silent_window_is_passed_over_and_keeps_its_record() {
    let (_home, bridge) = bridge();
    for number in 1..=2 {
        publish(&bridge, number, &record(number, &[]));
    }
    // Which one is asked first is up to the file system, so the first one asked stays silent.
    let first = std::sync::Mutex::new(None);
    let _windows = Windows::play(&bridge, move |number, _, content| {
        let silent = *first.lock().unwrap().get_or_insert(number);
        let titles: Vec<Value> = content["sessions"]
            .as_array()?
            .iter()
            .map(|session| json!({ "session": session, "title": "Name" }))
            .collect();
        (number != silent).then(|| json!({ "state": "titles", "titles": titles }))
    });
    let sessions: Vec<SessionKey> = (10..50).map(claude).collect();
    let titles = bridge.claude_titles(&sessions);
    assert_eq!(titles.len(), MAX_CLAUDE_TITLES);
    assert_eq!(files(&bridge, WINDOWS), 2);
    assert_eq!(files(&bridge, REQUESTS), 0);
}

#[test]
fn without_a_usable_window_there_are_no_titles() {
    let (_home, bridge) = bridge();
    assert!(bridge.claude_titles(&[claude(1)]).is_empty());
    let mut codex_only = record(1, &[]);
    codex_only["providers"] = json!(["codex"]);
    publish(&bridge, 1, &codex_only);
    let windows = Windows::play(&bridge, |_, _, _| refused("notFound"));
    assert!(bridge.claude_titles(&[claude(1)]).is_empty());
    assert!(windows.taken().is_empty());
    // An answer of another kind is no answer to this question.
    publish(&bridge, 2, &record(2, &[]));
    let _windows = Windows::play(&bridge, |_, _, _| ready(true));
    assert!(bridge.claude_titles(&[claude(1)]).is_empty());
}

#[tokio::test]
async fn a_title_reading_can_be_waited_for_again() {
    let (_home, bridge) = bridge();
    publish(&bridge, 1, &record(1, &[]));
    let (answer, may_answer) = std::sync::mpsc::channel();
    let _windows = Windows::play(&bridge, move |_, _, _| {
        may_answer.recv().unwrap();
        Some(json!({ "state": "titles", "titles": [{ "session": id(5), "title": "Name" }] }))
    });
    let mut reading = ClaudeTitleRead::start(bridge, vec![claude(5)]).unwrap();
    assert!(
        tokio::time::timeout(Duration::ZERO, reading.finished())
            .await
            .is_err()
    );
    answer.send(()).unwrap();
    assert_eq!(names(&reading.finished().await), [(id(5).as_str(), "Name")]);
}

#[test]
fn ids_have_the_agreed_form_and_never_repeat() {
    let ids: std::collections::HashSet<String> = (0..500).map(|_| new_id()).collect();
    assert_eq!(ids.len(), 500);
    assert!(ids.iter().all(|id| is_id(id)));
    for bad in [
        "",
        "x",
        &SESSION.to_uppercase().replace('1', "A"),
        &SESSION[1..],
    ] {
        assert!(!is_id(bad), "{bad}");
    }
}

#[test]
fn a_file_in_place_of_the_folder_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("bridge");
    fs::write(&folder, "").unwrap();
    assert!(VsCodeBridge::open(&folder).is_err());
    // Klauvie's own folder is made and sealed elsewhere, never here.
    assert!(VsCodeBridge::open(&home.path().join("missing/bridge")).is_err());
}

#[test]
fn any_window_that_answers_is_a_connection() {
    let (_home, bridge) = bridge();
    assert!(!bridge.answers(), "no window at all");

    // The record of a window that has crashed is no proof.
    publish(&bridge, 1, &record(1, &[]));
    assert!(!bridge.answers());
    assert_eq!(files(&bridge, REQUESTS), 0);

    publish(&bridge, 2, &record(2, &[r"C:\work"]));
    let windows = Windows::play(&bridge, |window, _, _| {
        (window == 2).then(|| json!({ "state": "titles", "titles": [] }))
    });
    assert!(bridge.answers());
    let taken = windows.taken();
    assert_eq!(taken.len(), 1);
    // The question names no conversation.
    assert_eq!(taken[0].2["sessions"], json!([]));
    assert_eq!(files(&bridge, REQUESTS), 0);
    assert_eq!(files(&bridge, REPLIES), 0);
}
