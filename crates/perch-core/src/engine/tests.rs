use std::sync::mpsc::{Sender, channel};

use super::*;
use crate::{
    catalog::{Entry, Kind},
    clipboard::{Capture, Origin},
    snippets::Snippet,
};

/// Records what the engine asks the system to do.
struct FakeHost(Mutex<Sender<String>>);

impl FakeHost {
    fn log(&self, line: String) -> Result<()> {
        let _ = lock(&self.0).send(line);
        Ok(())
    }
}

impl Host for FakeHost {
    fn launch_app(&self, target: &str, admin: bool) -> Result<()> {
        self.log(format!("launch {target} {admin}"))
    }
    fn open_path(&self, path: &str) -> Result<()> {
        self.log(format!("path {path}"))
    }
    fn open_url(&self, url: &str) -> Result<()> {
        self.log(format!("url {url}"))
    }
    fn reveal(&self, path: &str) -> Result<()> {
        self.log(format!("reveal {path}"))
    }
    fn clipboard_text(&self) -> Option<String> {
        Some("CLIP".into())
    }
    fn copy(&self, content: &Content) -> Result<()> {
        self.log(format!("copy {content:?}"))
    }
    fn paste(&self, content: &Content) -> Result<()> {
        self.log(format!("paste {content:?}"))
    }
    fn notify(&self, title: &str, body: &str) -> Result<()> {
        self.log(format!("notify {title}: {body}"))
    }
}

struct Fixture {
    engine: Arc<Engine>,
    log: std::sync::mpsc::Receiver<String>,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (sender, log) = channel();
        let paths = Paths {
            data: dir.path().join("data"),
            cache: dir.path().join("cache"),
        };
        let engine = Engine::open(paths, Arc::new(FakeHost(Mutex::new(sender)))).unwrap();
        catalog::replace(
            &mut engine.db(),
            &["Notepad", "Notes", "Paint"].map(|n| Entry {
                name: n.into(),
                kind: Kind::App,
                target: n.into(),
                alternates: Vec::new(),
            }),
        )
        .unwrap();
        Self {
            engine: Arc::new(engine),
            log,
            _dir: dir,
        }
    }

    fn titles(&self, query: &str) -> Vec<String> {
        self.engine
            .search(query)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.title)
            .collect()
    }

    /// Runs the first result and returns the effect.
    fn enter(&self, query: &str) -> Effect {
        let id = self.engine.search(query).unwrap().items[0].id.clone();
        self.engine.execute(query, &id, None).unwrap()
    }

    fn next(&self) -> String {
        self.log.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn workflow(&self, flows: &str) -> String {
        let json = format!(
            r#"{{"name":"Test","enabled":true,"variables":{{"who":"me"}},"flows":{flows}}}"#
        );
        self.engine
            .save_workflow(&serde_json::from_str(&json).unwrap())
            .unwrap()
    }
}

#[test]
fn learns_the_chosen_app() {
    let f = Fixture::new();
    assert_eq!(f.titles("not"), ["Notes", "Notepad"]);
    let id = "app:notepad";
    assert_eq!(f.engine.execute("not", id, None).unwrap(), Effect::Hide);
    assert_eq!(f.next(), "launch Notepad false");
    assert_eq!(f.titles("not"), ["Notepad", "Notes"]);
    f.engine.execute("not", id, Some(Verb::RunAsAdmin)).unwrap();
    assert_eq!(f.next(), "launch Notepad true");
    assert_eq!(history::queries(&f.engine.db()).unwrap(), ["not"]);
}

#[test]
fn only_displayed_results_and_their_verbs_can_run() {
    let f = Fixture::new();
    assert!(matches!(
        f.engine.execute("", "app:paint", None),
        Err(Error::NotFound(_))
    ));
    f.titles("paint");
    assert!(
        f.engine
            .execute("", "app:paint", Some(Verb::Delete))
            .is_err()
    );
}

#[test]
fn web_searches_claim_their_keyword_and_act_as_fallback() {
    let f = Fixture::new();
    assert_eq!(f.titles("g a&b"), ["Search Google for “a&b”"]);
    f.enter("g a&b");
    assert_eq!(f.next(), "url https://www.google.com/search?q=a%26b");
    assert_eq!(f.titles("zzz").len(), 3);
    assert!(f.titles("").is_empty());
}

#[test]
fn clipboard_mode_explains_itself_then_pastes_and_deletes() {
    let f = Fixture::new();
    assert_eq!(f.titles("clip "), ["Turn on clipboard history"]);
    assert_eq!(f.enter("clip"), Effect::SetQuery("clip ".into()));

    let mut settings = f.engine.settings();
    settings.clipboard.text = true;
    f.engine.save_settings(settings.clone()).unwrap();
    clipboard::record(
        &f.engine.db(),
        &f.engine.paths().clips(),
        &settings.clipboard,
        &Capture::Text("hello".into()),
        &Origin::default(),
        now(),
    )
    .unwrap();
    assert_eq!(f.enter("clip hel"), Effect::Hide);
    assert_eq!(f.next(), "paste Text(\"hello\")");
    let id = f.engine.search("clip ").unwrap().items[0].id.clone();
    assert_eq!(
        f.engine.execute("clip ", &id, Some(Verb::Delete)).unwrap(),
        Effect::Refresh
    );
    assert!(f.titles("clip ").is_empty());
}

#[test]
fn snippets_fill_placeholders() {
    let f = Fixture::new();
    let snippet = Snippet {
        id: 0,
        name: "Quote".into(),
        keyword: ";q".into(),
        content: "<{clipboard}>".into(),
    };
    snippets::save(&f.engine.db(), &snippet).unwrap();
    f.enter("snip quo");
    assert_eq!(f.next(), "paste Text(\"<CLIP>\")");
}

#[test]
fn keyword_workflow_runs_its_steps_in_order() {
    let f = Fixture::new();
    f.workflow(
        r#"[{"id":"a","trigger":{"type":"keyword","keyword":"shout","title":"Shout {query}","argument":"required"},
        "steps":[{"type":"transform","operation":"uppercase"},
                 {"type":"replace","find":"O","with":"0"},
                 {"type":"set_variable","name":"x","value":"{query}!"},
                 {"type":"open_url","url":"https://e.com/?q={query}"},
                 {"type":"copy_text","text":"{var:x} {var:who}","paste":false},
                 {"type":"write_file","path":"log.txt","text":"{query}","append":true},
                 {"type":"condition","left":"{query}","operator":"equals","right":"no"},
                 {"type":"notify","title":"never","body":""}]}]"#,
    );
    assert_eq!(f.titles("sho"), ["Shout "]);
    assert_eq!(f.enter("shout"), Effect::SetQuery("shout ".into()));
    assert_eq!(f.titles("shout so so"), ["Shout so so"]);
    f.enter("shout so so");
    assert_eq!(f.next(), "url https://e.com/?q=S0%20S0");
    assert_eq!(f.next(), "copy Text(\"S0 S0! me\")");
    assert!(f.log.recv_timeout(Duration::from_millis(200)).is_err());
    let written = f.engine.paths().workflows().join("wf-test/log.txt");
    assert_eq!(std::fs::read_to_string(written).unwrap(), "S0 S0");
}

#[test]
fn disabled_workflows_do_nothing() {
    let f = Fixture::new();
    let id = f.workflow(r#"[{"id":"a","trigger":{"type":"hotkey","shortcut":"Ctrl+1"}}]"#);
    assert_eq!(f.engine.hotkey_flows().len(), 1);
    let mut workflow = f.engine.workflows().remove(0);
    workflow.enabled = false;
    f.engine.save_workflow(&workflow).unwrap();
    assert!(f.engine.hotkey_flows().is_empty());
    assert!(f.engine.run_flow(&id, "a", "", &[]).is_err());
}

#[test]
fn list_filter_narrows_its_items() {
    let f = Fixture::new();
    f.workflow(
        r#"[{"id":"a","trigger":{"type":"list_filter","keyword":"env","title":"Environments","items":[
            {"title":"Staging","arg":"s"},{"title":"Production","arg":"p"}]},
            "steps":[{"type":"notify","title":"{query}","body":"{var:who}"}]}]"#,
    );
    assert_eq!(f.titles("env").first().unwrap(), "Environments");
    assert_eq!(f.titles("env "), ["Staging", "Production"]);
    f.enter("env prod");
    assert_eq!(f.next(), "notify p: me");
}

#[cfg(unix)]
#[test]
fn script_filter_returns_results_and_is_cancelled_by_typing() {
    let f = Fixture::new();
    f.workflow(
        r#"[{"id":"a","trigger":{"type":"script_filter","keyword":"find","title":"Find","script":{
            "interpreter":"bash","source":"[ \"$1\" = slow ] && sleep 20; echo '{\"items\":[{\"title\":\"One\",\"arg\":\"1\",\"variables\":{\"v\":\"x\"}},{\"title\":\"Help\",\"valid\":false,\"autocomplete\":\"more\"}]}'"}},
            "steps":[{"type":"notify","title":"{query}","body":"{var:v}"}]}]"#,
    );
    let results = f.engine.search("find it").unwrap();
    assert!(results.items.is_empty() && results.script_delay.is_some());
    let items = f.engine.run_script_filter("find it").unwrap();
    f.engine.execute("find it", &items[0].id, None).unwrap();
    assert_eq!(f.next(), "notify 1: x");
    assert_eq!(
        f.engine.execute("find it", &items[1].id, None).unwrap(),
        Effect::SetQuery("find more".into())
    );

    f.engine.search("find slow").unwrap();
    let engine = Arc::clone(&f.engine);
    let slow = std::thread::spawn(move || engine.run_script_filter("find slow"));
    std::thread::sleep(Duration::from_millis(300));
    f.engine.search("find slower").unwrap();
    assert!(matches!(slow.join().unwrap(), Err(Error::Cancelled)));
}

#[cfg(unix)]
#[test]
fn failing_script_is_reported() {
    let f = Fixture::new();
    f.workflow(
        r#"[{"id":"a","trigger":{"type":"keyword","keyword":"boom","title":"Boom","argument":"none"},
        "steps":[{"type":"run_script","script":{"interpreter":"bash","source":"echo nope >&2; exit 1"}}]}]"#,
    );
    f.enter("boom");
    assert_eq!(f.next(), "notify Workflow stopped: The script failed: nope");
}

#[test]
fn typing_pace_sets_the_script_delay() {
    let start = Instant::now();
    let run = |gap: u64| {
        let mut pace = Pace::default();
        (0..12)
            .map(|i| pace.feed(start + Duration::from_millis(gap * i)))
            .last()
            .unwrap()
    };
    assert_eq!(run(20), Duration::from_millis(100));
    assert_eq!(run(200), Duration::from_millis(300));
    assert_eq!(run(1_000), Duration::from_millis(800));
}
