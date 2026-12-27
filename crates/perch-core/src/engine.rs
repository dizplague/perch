//! Ties search, storage and actions together.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use rusqlite::Connection;
use serde::Serialize;

use crate::{
    Error, Result,
    bookmarks::{self, Bookmark},
    catalog, clipboard, db, files, history, knowledge,
    model::{Action, Content, Effect, Host, Icon, Item, Verb},
    now,
    settings::Settings,
    snippets, template,
    text::{normalise, url_encode},
    workflow::{
        Argument, Flow, Trigger, Workflow, run,
        script::{self, Run},
        store::Store,
    },
};

const MAX_RESULTS: usize = 30;
/// Result sets kept, so that Enter still works on a list that is just being replaced.
const REMEMBERED: usize = 4;

/// Where Perch keeps its data.
#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    #[must_use]
    pub fn database(&self) -> PathBuf {
        self.data.join("perch.db")
    }
    #[must_use]
    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }
    #[must_use]
    pub fn clips(&self) -> PathBuf {
        self.data.join("clipboard")
    }
    #[must_use]
    pub fn workflows(&self) -> PathBuf {
        self.data.join("workflows")
    }
}

/// What a provider says about a query.
enum Outcome {
    Pass,
    Add(Vec<Item>),
    /// These are the results; ask nobody else.
    Claim(Vec<Item>),
}

#[derive(Debug, Default, Serialize)]
pub struct Results {
    pub items: Vec<Item>,
    /// A script filter wants to run after this many milliseconds without typing.
    pub script_delay: Option<u64>,
}

/// Estimates how long to wait before the user has finished typing.
#[derive(Default)]
struct Pace {
    last: Option<Instant>,
    average: Option<Duration>,
}

impl Pace {
    fn feed(&mut self, at: Instant) -> Duration {
        const PAUSE: Duration = Duration::from_millis(1_500);
        if let Some(gap) = self
            .last
            .replace(at)
            .map(|last| at.saturating_duration_since(last))
            && gap < PAUSE
        {
            self.average = Some(self.average.map_or(gap, |a| (a * 3 + gap) / 4));
        }
        self.average
            .map_or(Duration::from_millis(250), |a| a * 3 / 2)
            .clamp(Duration::from_millis(100), Duration::from_millis(800))
    }
}

pub struct Engine {
    db: Mutex<Connection>,
    settings: RwLock<Settings>,
    workflows: RwLock<Vec<Workflow>>,
    bookmarks: RwLock<Vec<Bookmark>>,
    recent: Mutex<VecDeque<HashMap<String, Item>>>,
    pace: Mutex<Pace>,
    /// Increases with every search. A running script filter stops when it no longer matches.
    generation: AtomicU64,
    store: Store,
    paths: Paths,
    host: Arc<dyn Host>,
}

/// A panic elsewhere must not disable the launcher; our guarded data stays consistent.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    pub fn open(paths: Paths, host: Arc<dyn Host>) -> Result<Self> {
        for folder in [&paths.data, &paths.cache] {
            std::fs::create_dir_all(folder).map_err(|source| Error::File {
                path: folder.clone(),
                source,
            })?;
        }
        let engine = Self {
            db: Mutex::new(db::open(&paths.database())?),
            settings: RwLock::new(Settings::load(&paths.settings())),
            workflows: RwLock::default(),
            bookmarks: RwLock::default(),
            recent: Mutex::default(),
            pace: Mutex::default(),
            generation: AtomicU64::new(0),
            store: Store::new(paths.workflows()),
            paths,
            host,
        };
        engine.reload_workflows();
        engine.prune()?;
        Ok(engine)
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        lock(&self.db)
    }

    #[must_use]
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn save_settings(&self, settings: Settings) -> Result<()> {
        settings.validate()?;
        settings.save(&self.paths.settings())?;
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = settings;
        self.prune()
    }

    /// Deletes expired usage and clipboard entries. Call regularly.
    pub fn prune(&self) -> Result<()> {
        let settings = self.settings();
        let db = self.db();
        knowledge::prune(&db, now())?;
        clipboard::prune(&db, &self.paths.clips(), &settings.clipboard, now())
    }

    pub fn load_bookmarks(&self, browser_folders: &[PathBuf]) {
        let loaded = bookmarks::load(browser_folders);
        *self
            .bookmarks
            .write()
            .unwrap_or_else(PoisonError::into_inner) = loaded;
    }

    // ---- Workflows ----

    #[must_use]
    pub fn workflows(&self) -> Vec<Workflow> {
        self.workflows
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn reload_workflows(&self) {
        *self
            .workflows
            .write()
            .unwrap_or_else(PoisonError::into_inner) = self.store.load();
    }

    pub fn save_workflow(&self, workflow: &Workflow) -> Result<String> {
        let id = self.store.save(workflow)?;
        self.reload_workflows();
        Ok(id)
    }

    pub fn delete_workflow(&self, id: &str) -> Result<()> {
        self.store.delete(id)?;
        self.reload_workflows();
        Ok(())
    }

    pub fn import_workflow(&self, path: &Path) -> Result<String> {
        let id = self.store.import(path)?;
        self.reload_workflows();
        Ok(id)
    }

    pub fn export_workflow(&self, id: &str, to: &Path) -> Result<()> {
        self.store.export(id, to)
    }

    /// `(shortcut, workflow, flow)` for every enabled hotkey trigger.
    #[must_use]
    pub fn hotkey_flows(&self) -> Vec<(String, String, String)> {
        self.workflows()
            .into_iter()
            .filter(|w| w.enabled)
            .flat_map(|w| {
                let id = w.id;
                w.flows.into_iter().filter_map(move |f| match f.trigger {
                    Trigger::Hotkey { shortcut } => Some((shortcut, id.clone(), f.id)),
                    _ => None,
                })
            })
            .collect()
    }

    pub fn run_flow(
        &self,
        workflow: &str,
        flow: &str,
        arg: &str,
        variables: &[(String, String)],
    ) -> Result<()> {
        let workflows = self.workflows();
        let (workflow, flow) = workflows
            .iter()
            .filter(|w| w.enabled && w.id == workflow)
            .find_map(|w| Some((w, w.flows.iter().find(|f| f.id == flow)?)))
            .ok_or(Error::NotFound("The workflow"))?;
        let environment = run::Environment {
            host: self.host.as_ref(),
            folder: &self.store.folder(&workflow.id)?,
            cache: &self.paths.cache,
        };
        run::run(&environment, workflow, flow, arg, variables)
    }

    /// Runs a flow on its own thread and reports a failure as a notification.
    pub fn start_flow(
        self: &Arc<Self>,
        workflow: String,
        flow: String,
        arg: String,
        variables: Vec<(String, String)>,
    ) {
        let engine = Arc::clone(self);
        std::thread::spawn(move || {
            if let Err(e) = engine.run_flow(&workflow, &flow, &arg, &variables) {
                log::warn!("workflow {workflow}: {e}");
                let _ = engine.host.notify("Workflow stopped", &e.to_string());
            }
        });
    }

    // ---- Search ----

    pub fn search(&self, query: &str) -> Result<Results> {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let delay = lock(&self.pace).feed(Instant::now());
        let settings = self.settings();
        let workflows = self.workflows();
        let script_waiting = script_filter(&workflows, query).is_some();

        let mut items = Vec::new();
        let mut claimed = false;
        if !query.trim().is_empty() || query.starts_with(' ') {
            let providers: [(&str, &dyn Fn() -> Result<Outcome>); 4] = [
                ("modes", &|| self.modes(query, &settings)),
                ("workflows", &|| Ok(search_workflows(&workflows, query))),
                ("web", &|| Ok(search_web(&settings, query))),
                ("catalog", &|| self.catalog(query, &settings)),
            ];
            for (name, provider) in providers {
                match provider() {
                    Ok(Outcome::Pass) => {}
                    Ok(Outcome::Add(mut more)) => items.append(&mut more),
                    Ok(Outcome::Claim(only)) => {
                        items = only;
                        claimed = true;
                        break;
                    }
                    // One broken provider must not take the others down.
                    Err(e) => log::error!("{name} search failed: {e}"),
                }
            }
        }
        if !claimed {
            let mut seen = HashSet::new();
            items.retain(|i| seen.insert(i.id.clone()));
            knowledge::sort(&self.db(), &mut items, query, now())?;
            items.truncate(MAX_RESULTS);
            if items.is_empty() {
                items = fallbacks(&settings, query);
            }
        }
        self.remember(&items);
        Ok(Results {
            items,
            script_delay: script_waiting.then(|| u64::try_from(delay.as_millis()).unwrap_or(800)),
        })
    }

    /// Runs the script filter for `query`. Fails with [`Error::Cancelled`] if a newer search starts.
    pub fn run_script_filter(&self, query: &str) -> Result<Vec<Item>> {
        let generation = self.generation.load(Ordering::SeqCst);
        let workflows = self.workflows();
        let Some((workflow, flow, script, arg)) = script_filter(&workflows, query) else {
            return Ok(Vec::new());
        };
        let variables: Vec<_> = workflow.variables.clone().into_iter().collect();
        let output = script::run(&Run {
            script,
            arg,
            variables: &variables,
            folder: &self.store.folder(&workflow.id)?,
            cache: &self.paths.cache,
            cancelled: &|| self.generation.load(Ordering::SeqCst) != generation,
        })?;
        let items = run::parse_filter(&output, workflow, flow)?;
        self.remember(&items);
        Ok(items)
    }

    fn modes(&self, query: &str, settings: &Settings) -> Result<Outcome> {
        if let Some(name) = query.strip_prefix([' ', '\'']) {
            let items = files::search(&self.db(), name)?;
            if items.is_empty() && settings.file_folders.is_empty() {
                return Ok(Outcome::Claim(vec![settings_item(
                    "Choose folders to search",
                    "File search has no folders yet",
                )]));
            }
            return Ok(Outcome::Claim(items));
        }
        if let Some(text) = argument(query, "clip") {
            let c = &settings.clipboard;
            let items = clipboard::search(&self.db(), &self.paths.clips(), text, now())?;
            if items.is_empty() && !(c.text || c.images || c.files) {
                return Ok(Outcome::Claim(vec![settings_item(
                    "Turn on clipboard history",
                    "Perch does not record anything until you do",
                )]));
            }
            return Ok(Outcome::Claim(items));
        }
        if let Some(text) = argument(query, "snip") {
            return Ok(Outcome::Claim(snippets::search(&self.db(), text)?));
        }
        let commands = [
            (
                "clip",
                "Clipboard history",
                "text",
                Action::SetQuery("clip ".into()),
            ),
            (
                "snip",
                "Snippets",
                "snippet",
                Action::SetQuery("snip ".into()),
            ),
            (
                "perch settings",
                "Perch Settings",
                "settings",
                Action::OpenSettings,
            ),
        ];
        let typed = query.trim().to_lowercase();
        let items: Vec<Item> = commands
            .into_iter()
            .filter(|(keyword, title, ..)| {
                typed.len() > 1
                    && (keyword.starts_with(&typed) || title.to_lowercase().starts_with(&typed))
            })
            .map(|(keyword, title, symbol, action)| Item {
                id: format!("command:{keyword}"),
                title: title.into(),
                subtitle: "Perch".into(),
                icon: Icon::Symbol(symbol),
                action,
            })
            .collect();
        Ok(if items.is_empty() {
            Outcome::Pass
        } else {
            Outcome::Add(items)
        })
    }

    fn catalog(&self, query: &str, settings: &Settings) -> Result<Outcome> {
        let db = self.db();
        let mut items = catalog::search(&db, query)?;
        if settings.search_bookmarks {
            let bookmarks = self
                .bookmarks
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            items.append(&mut bookmarks::search(&bookmarks, query));
        }
        items.append(&mut history::search_urls(&db, query)?);
        Ok(Outcome::Add(items))
    }

    fn remember(&self, items: &[Item]) {
        let mut recent = lock(&self.recent);
        recent.push_front(items.iter().map(|i| (i.id.clone(), i.clone())).collect());
        recent.truncate(REMEMBERED);
    }

    fn find(&self, id: &str) -> Result<Item> {
        lock(&self.recent)
            .iter()
            .find_map(|set| set.get(id))
            .cloned()
            .ok_or(Error::NotFound("This result"))
    }

    /// Operations available for a displayed item.
    pub fn verbs(&self, id: &str) -> Result<&'static [Verb]> {
        Ok(self.find(id)?.verbs())
    }

    // ---- Actions ----

    /// Performs `verb` (by default the first one) on a displayed item.
    pub fn execute(self: &Arc<Self>, query: &str, id: &str, verb: Option<Verb>) -> Result<Effect> {
        let item = self.find(id)?;
        let Some(verb) = verb.or_else(|| item.verbs().first().copied()) else {
            return Ok(Effect::Refresh);
        };
        if !item.verbs().contains(&verb) {
            return Err(Error::invalid("This action is not available here."));
        }
        let effect = self.perform(&item, verb)?;
        // The action itself worked, so a failure to learn from it is only logged.
        if effect == Effect::Hide
            && let Err(e) = self.learn(&item, query)
        {
            log::error!("cannot record usage: {e}");
        }
        Ok(effect)
    }

    fn perform(self: &Arc<Self>, item: &Item, verb: Verb) -> Result<Effect> {
        let host = self.host.as_ref();
        let copy = |text: &str| host.copy(&Content::Text(text.to_owned()));
        match (&item.action, verb) {
            (Action::LaunchApp(target), _) => host.launch_app(target, verb == Verb::RunAsAdmin)?,
            (Action::OpenPath(path), Verb::Reveal) => host.reveal(path)?,
            (Action::OpenPath(path), Verb::CopyPath) => copy(path)?,
            (Action::OpenPath(path), _) => host.open_path(path)?,
            (Action::OpenUrl(url), Verb::CopyUrl) => copy(url)?,
            (Action::OpenUrl(url), _) => host.open_url(url)?,
            (Action::PasteClip(id), Verb::Delete) => {
                clipboard::delete(&self.db(), &self.paths.clips(), *id)?;
                return Ok(Effect::Refresh);
            }
            (Action::PasteClip(id), _) => {
                let content = clipboard::get(&self.db(), &self.paths.clips(), *id)?;
                self.deliver(&content, verb)?;
            }
            (Action::PasteSnippet(id), _) => {
                let text = self.snippet_text(*id)?;
                self.deliver(&Content::Text(text), verb)?;
            }
            (
                Action::RunFlow {
                    workflow,
                    flow,
                    arg,
                    variables,
                },
                _,
            ) => {
                self.start_flow(
                    workflow.clone(),
                    flow.clone(),
                    arg.clone(),
                    variables.clone(),
                );
            }
            (Action::SetQuery(query), _) => return Ok(Effect::SetQuery(query.clone())),
            (Action::OpenSettings, _) => return Ok(Effect::OpenSettings),
            (Action::None, _) => return Ok(Effect::Refresh),
        }
        Ok(Effect::Hide)
    }

    fn deliver(&self, content: &Content, verb: Verb) -> Result<()> {
        if verb == Verb::Copy {
            self.host.copy(content)
        } else {
            self.host.paste(content)
        }
    }

    /// Snippet text with its placeholders filled in.
    pub fn snippet_text(&self, id: i64) -> Result<String> {
        let snippet = snippets::get(&self.db(), id)?;
        let clipboard = snippet
            .content
            .contains("{clipboard}")
            .then(|| self.host.clipboard_text())
            .flatten();
        let context = template::Context {
            clipboard: clipboard.as_deref(),
            ..Default::default()
        };
        Ok(template::expand(
            &snippet.content,
            &context,
            chrono::Local::now(),
        ))
    }

    fn learn(&self, item: &Item, query: &str) -> Result<()> {
        let db = self.db();
        history::record_query(&db, query, now())?;
        match &item.action {
            // Clipboard entries are temporary, so there is nothing to learn from them.
            Action::PasteClip(_) => return Ok(()),
            Action::OpenPath(path) => files::mark_used(&db, path, now())?,
            Action::LaunchApp(_) => catalog::mark_used(&db, &item.id, now())?,
            // A web search is found again through the query history.
            Action::OpenUrl(_) if item.id.starts_with("web:") => {}
            Action::OpenUrl(url) if url.starts_with("http") => {
                history::record_url(&db, url, now())?
            }
            Action::OpenUrl(_) => catalog::mark_used(&db, &item.id, now())?,
            _ => {}
        }
        knowledge::record(&db, &item.id, query, now())
    }
}

/// The text after `keyword` and a space.
fn argument<'a>(query: &'a str, keyword: &str) -> Option<&'a str> {
    let (first, rest) = query.split_once(' ')?;
    first.eq_ignore_ascii_case(keyword).then_some(rest)
}

fn settings_item(title: &str, subtitle: &str) -> Item {
    Item {
        id: format!("settings:{title}"),
        title: title.into(),
        subtitle: subtitle.into(),
        icon: Icon::Symbol("settings"),
        action: Action::OpenSettings,
    }
}

fn enabled_flows(workflows: &[Workflow]) -> impl Iterator<Item = (&Workflow, &Flow)> {
    workflows
        .iter()
        .filter(|w| w.enabled)
        .flat_map(|w| w.flows.iter().map(move |f| (w, f)))
}

fn script_filter<'a>(
    workflows: &'a [Workflow],
    query: &'a str,
) -> Option<(&'a Workflow, &'a Flow, &'a crate::workflow::Script, &'a str)> {
    enabled_flows(workflows).find_map(|(w, f)| match &f.trigger {
        Trigger::ScriptFilter {
            keyword, script, ..
        } => Some((w, f, script, argument(query, keyword)?.trim())),
        _ => None,
    })
}

fn search_workflows(workflows: &[Workflow], query: &str) -> Outcome {
    let typed = query.to_lowercase();
    let mut items = Vec::new();
    let mut claimed = false;
    for (workflow, flow) in enabled_flows(workflows) {
        let Some(keyword) = flow.trigger.keyword() else {
            continue;
        };
        let arg = argument(query, keyword).map(str::trim);
        if arg.is_none() && !keyword.to_lowercase().starts_with(&typed) {
            continue;
        }
        let id = format!("flow:{}/{}", workflow.id, flow.id);
        let run = |arg: &str| Action::RunFlow {
            workflow: workflow.id.clone(),
            flow: flow.id.clone(),
            arg: arg.to_owned(),
            variables: Vec::new(),
        };
        let item = |id: String, title: &str, subtitle: &str, action| Item {
            id,
            title: title.to_owned(),
            subtitle: if subtitle.is_empty() {
                workflow.name.clone()
            } else {
                subtitle.to_owned()
            },
            icon: Icon::Symbol("workflow"),
            action,
        };
        let complete = Action::SetQuery(format!("{keyword} "));
        match &flow.trigger {
            Trigger::Keyword {
                title,
                subtitle,
                argument,
                ..
            } => {
                let text = arg.unwrap_or_default();
                if *argument == Argument::None && !text.is_empty() {
                    continue;
                }
                claimed |= arg.is_some();
                let action = if *argument == Argument::Required && text.is_empty() {
                    complete
                } else {
                    run(text)
                };
                items.push(item(
                    id,
                    &title.replace("{query}", text),
                    &subtitle.replace("{query}", text),
                    action,
                ));
            }
            Trigger::ScriptFilter { title, .. } => {
                claimed |= arg.is_some();
                // Once the keyword is complete, the script supplies the results.
                if arg.is_none() {
                    items.push(item(id, title, "", complete));
                }
            }
            Trigger::ListFilter {
                title, items: list, ..
            } => {
                let Some(arg) = arg else {
                    items.push(item(id, title, "", complete));
                    continue;
                };
                claimed = true;
                let wanted = normalise(arg);
                items.extend(
                    list.iter()
                        .filter(|entry| {
                            let text = normalise(&format!("{} {}", entry.title, entry.subtitle));
                            wanted.split(' ').all(|word| text.contains(word))
                        })
                        .map(|e| {
                            item(
                                format!("{id}/{}", e.title),
                                &e.title,
                                &e.subtitle,
                                run(&e.arg),
                            )
                        }),
                );
            }
            Trigger::Hotkey { .. } => {}
        }
    }
    match (claimed, items.is_empty()) {
        (true, _) => Outcome::Claim(items),
        (false, true) => Outcome::Pass,
        (false, false) => Outcome::Add(items),
    }
}

fn web_item(search: &crate::settings::WebSearch, text: &str) -> Item {
    Item {
        id: format!("web:{}", search.keyword),
        title: format!("Search {} for “{text}”", search.name),
        subtitle: "Opens in your browser".into(),
        icon: Icon::Symbol("web"),
        action: Action::OpenUrl(search.url.replace("{query}", &url_encode(text))),
    }
}

fn search_web(settings: &Settings, query: &str) -> Outcome {
    settings
        .web_searches
        .iter()
        .find_map(|s| Some((s, argument(query, &s.keyword)?.trim())))
        .filter(|(_, text)| !text.is_empty())
        .map_or(Outcome::Pass, |(s, text)| {
            Outcome::Claim(vec![web_item(s, text)])
        })
}

fn fallbacks(settings: &Settings, query: &str) -> Vec<Item> {
    let text = query.trim();
    if text.is_empty() {
        return Vec::new();
    }
    settings
        .web_searches
        .iter()
        .filter(|s| s.fallback)
        .map(|s| web_item(s, text))
        .collect()
}

#[cfg(test)]
mod tests;
