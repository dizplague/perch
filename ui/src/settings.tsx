import { useCallback, useEffect, useState } from "react";
import { get, on, type Retention, type Settings, type Snippet, type Status } from "./api";
import { ConfirmButton, Row, Select, ShortcutField, TextField, Toggle } from "./controls";
import { Workflows } from "./workflows";

const tabs = ["General", "Search", "Clipboard", "Snippets", "Workflows", "Data"] as const;
type Tab = (typeof tabs)[number];
export type Report = (messages: string[]) => void;
type Change = (patch: Partial<Settings>) => void;

export function SettingsView() {
  const [tab, setTab] = useState<Tab>("General");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [messages, setMessages] = useState<string[]>([]);

  useEffect(() => {
    get("get_settings").then(setSettings, (e) => setMessages([String(e)]));
  }, []);

  const change: Change = async (patch) => {
    if (!settings) return;
    const next = { ...settings, ...patch };
    setSettings(next);
    try {
      setMessages(await get("save_settings", { settings: next }));
    } catch (e) {
      // Nothing was saved, so show what is really in effect.
      setMessages([String(e)]);
      setSettings({ ...settings });
    }
  };

  return (
    <div className="settings">
      <nav aria-label="Settings sections">
        <h1>Perch</h1>
        {tabs.map((name) => (
          <button
            key={name} type="button" aria-current={name === tab ? "page" : undefined}
            onClick={() => { setTab(name); setMessages([]); }}
          >
            {name}
          </button>
        ))}
      </nav>
      <main>
        <h2>{tab}</h2>
        {messages.map((m) => <p key={m} className="message" role="alert">{m}</p>)}
        {settings && tab === "General" && <General settings={settings} change={change} />}
        {settings && tab === "Search" && <Search settings={settings} change={change} report={setMessages} />}
        {settings && tab === "Clipboard" && <Clipboard settings={settings} change={change} report={setMessages} />}
        {settings && tab === "Snippets" && <Snippets settings={settings} change={change} report={setMessages} />}
        {tab === "Workflows" && <Workflows report={setMessages} />}
        {tab === "Data" && <Data report={setMessages} />}
      </main>
    </div>
  );
}

type Section = { settings: Settings; change: Change };
type Reporting = Section & { report: Report };

function General({ settings, change }: Section) {
  return (
    <>
      <Row label="Open Perch" hint="Select the shortcut, then press the keys you want.">
        <ShortcutField value={settings.hotkey} onChange={(hotkey) => change({ hotkey })} />
        {settings.hotkey !== "Alt+Space" && (
          <button type="button" onClick={() => change({ hotkey: "Alt+Space" })}>Use Alt+Space</button>
        )}
      </Row>
      <Row label="Double-tap a key" hint="Also opens Perch. Perch listens for key presses while this is on.">
        <Select
          label="Double-tap a key" value={settings.double_tap} onChange={(double_tap) => change({ double_tap })}
          options={[["off", "Off"], ["ctrl", "Ctrl"], ["shift", "Shift"], ["alt", "Alt"]]}
        />
      </Row>
      <Toggle
        label="Start when I sign in" value={settings.launch_at_login}
        onChange={(launch_at_login) => change({ launch_at_login })}
      />
      <Row label="Appearance">
        <Select
          label="Appearance" value={settings.theme} onChange={(theme) => change({ theme })}
          options={[["system", "Same as Windows"], ["light", "Light"], ["dark", "Dark"]]}
        />
      </Row>
      <Row label="Accent colour">
        <input
          key={settings.accent} type="color" aria-label="Accent colour" defaultValue={settings.accent}
          onBlur={(e) => e.target.value !== settings.accent && change({ accent: e.target.value })}
        />
      </Row>
    </>
  );
}

function Search({ settings, change, report }: Reporting) {
  const [status, setStatus] = useState<Status | null>(null);
  useEffect(() => {
    const load = () => void get("status").then(setStatus, () => {});
    load();
    const timer = setInterval(load, 2000);
    return () => clearInterval(timer);
  }, []);
  const folders = settings.file_folders;
  const searches = settings.web_searches;
  const setSearch = (index: number, patch: Partial<(typeof searches)[number]>) =>
    change({ web_searches: searches.map((s, i) => (i === index ? { ...s, ...patch } : s)) });

  async function addFolder() {
    try {
      const folder = await get("pick_folder");
      if (folder && !folders.includes(folder)) change({ file_folders: [...folders, folder] });
    } catch (e) {
      report([String(e)]);
    }
  }
  function addSearch() {
    let number = 1;
    while (searches.some((s) => s.keyword === `web${number}`)) number++;
    const added = { keyword: `web${number}`, name: "New search", url: "https://example.com/?q={query}", fallback: false };
    change({ web_searches: [...searches, added] });
  }
  return (
    <>
      <h3>Folders for file search</h3>
      <p className="hint">
        Start a search with a space to find files by name.{" "}
        {status && (status.indexing ? "Scanning now." : `${status.files.toLocaleString()} files and folders indexed.`)}
      </p>
      <ul className="list">
        {folders.map((folder) => (
          <li key={folder}>
            <span className="grow path">{folder}</span>
            <button type="button" onClick={() => change({ file_folders: folders.filter((f) => f !== folder) })}>
              Remove
            </button>
          </li>
        ))}
      </ul>
      <button type="button" onClick={addFolder}>Add folder…</button>
      <Toggle
        label="Search browser bookmarks" hint="From Chrome, Edge and Brave." value={settings.search_bookmarks}
        onChange={(search_bookmarks) => change({ search_bookmarks })}
      />
      <h3>Web searches</h3>
      <p className="hint">Type the keyword, a space and your search. {"{query}"} marks where the search goes.</p>
      <div className="grid" role="group" aria-label="Web searches">
        {searches.map((s, i) => (
          <div className="web" key={i}>
            <TextField label="Keyword" value={s.keyword} onCommit={(keyword) => setSearch(i, { keyword })} />
            <TextField label="Name" value={s.name} onCommit={(name) => setSearch(i, { name })} />
            <TextField label="Address" value={s.url} onCommit={(url) => setSearch(i, { url })} />
            <label className="check">
              <input type="checkbox" checked={s.fallback} onChange={(e) => setSearch(i, { fallback: e.target.checked })} />
              Suggest when nothing is found
            </label>
            <button type="button" onClick={() => change({ web_searches: searches.filter((_, n) => n !== i) })}>
              Remove
            </button>
          </div>
        ))}
      </div>
      <button type="button" onClick={addSearch}>Add web search</button>
    </>
  );
}

const retentions: [Retention, string][] = [
  ["1d", "24 hours"], ["7d", "7 days"], ["28d", "28 days"], ["84d", "84 days"],
];

function Clipboard({ settings, change, report }: Reporting) {
  const c = settings.clipboard;
  const set = (patch: Partial<typeof c>) => change({ clipboard: { ...c, ...patch } });
  const kinds = [
    ["Text", "text", "text_retention"], ["Images", "images", "image_retention"], ["Files", "files", "file_retention"],
  ] as const;
  return (
    <>
      <p className="hint">
        Type “clip” in Perch to browse what you copied. The history is stored on this PC without encryption, so
        programs you run can read it.
      </p>
      {kinds.map(([name, kind, retention]) => (
        <div className="paired" key={kind}>
          <Toggle label={`Remember ${name.toLowerCase()}`} value={c[kind]} onChange={(v) => set({ [kind]: v })} />
          <Select
            label={`Keep ${name.toLowerCase()} for`} value={c[retention]} options={retentions}
            onChange={(v) => set({ [retention]: v })}
          />
        </div>
      ))}
      <Toggle
        label="Skip private copies" hint="Password managers mark what they copy. Perch then never reads it."
        value={c.ignore_concealed} onChange={(ignore_concealed) => set({ ignore_concealed })}
      />
      <h3>Never remember from these programs</h3>
      <TextField
        label="Ignored programs, one per line" lines={6} code value={c.ignored_apps.join("\n")}
        onCommit={(text) => set({ ignored_apps: text.split("\n").map((l) => l.trim()).filter(Boolean) })}
      />
      <p className="hint">One program file per line, such as KeePass.exe.</p>
      <ConfirmButton
        question="Delete everything in the history?"
        onConfirm={() => get("clear_clipboard").then(() => report([]), (e) => report([String(e)]))}
      >
        Clear history
      </ConfirmButton>
    </>
  );
}

function Snippets({ settings, change, report }: Reporting) {
  const [all, setAll] = useState<Snippet[]>([]);
  const [draft, setDraft] = useState<Snippet | null>(null);
  const load = useCallback(() => get("list_snippets").then(setAll, (e) => report([String(e)])), [report]);
  useEffect(() => void load(), [load]);

  async function run(action: Promise<unknown>) {
    try {
      await action;
      report([]);
      setDraft(null);
      await load();
    } catch (e) {
      report([String(e)]);
    }
  }
  return (
    <>
      <Toggle
        label="Expand snippets as I type"
        hint="Perch then listens to your typing in every program to spot keywords. It keeps only the last few characters, in memory."
        value={settings.expand_snippets} onChange={(expand_snippets) => change({ expand_snippets })}
      />
      <Toggle
        label="Restore the clipboard afterwards" hint="Text formatting on the clipboard is not kept."
        value={settings.restore_clipboard} onChange={(restore_clipboard) => change({ restore_clipboard })}
      />
      <h3>Your snippets</h3>
      {!all.length && !draft && <p className="hint">No snippets yet. Type “snip” in Perch to find them later.</p>}
      <ul className="list">
        {all.map((s) => (
          <li key={s.id}>
            <span className="grow">{s.name}</span>
            {s.keyword && <code>{s.keyword}</code>}
            <button type="button" onClick={() => setDraft(s)}>Edit</button>
          </li>
        ))}
      </ul>
      {draft ? (
        <form className="card" onSubmit={(e) => { e.preventDefault(); void run(get("save_snippet", { snippet: draft })); }}>
          <label>Name<input type="text" autoFocus value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} /></label>
          <label>
            Keyword to type
            <input
              type="text" className="code" placeholder=";mail" value={draft.keyword}
              onChange={(e) => setDraft({ ...draft, keyword: e.target.value })}
            />
          </label>
          <label>Text<textarea rows={5} value={draft.content} onChange={(e) => setDraft({ ...draft, content: e.target.value })} /></label>
          <p className="hint">You can use {"{date}"}, {"{time}"}, {"{datetime}"} and {"{clipboard}"}.</p>
          <div className="buttons">
            <button type="submit" className="primary">Save snippet</button>
            <button type="button" onClick={() => setDraft(null)}>Cancel</button>
            {draft.id !== 0 && (
              <ConfirmButton question="Delete this snippet?" onConfirm={() => void run(get("delete_snippet", { id: draft.id }))}>
                Delete
              </ConfirmButton>
            )}
          </div>
        </form>
      ) : (
        <button type="button" onClick={() => setDraft({ id: 0, name: "", keyword: "", content: "" })}>Add snippet</button>
      )}
    </>
  );
}

function Data({ report }: { report: Report }) {
  const [status, setStatus] = useState<Status | null>(null);
  useEffect(() => {
    const load = () => void get("status").then(setStatus, (e) => report([String(e)]));
    load();
    return on("settings-changed", load);
  }, [report]);
  return (
    <>
      <Row label="What Perch has learned" hint="Past searches, opened addresses and how often you use each item.">
        <ConfirmButton
          question="Forget all of it?"
          onConfirm={() => get("clear_learning").then(() => report([]), (e) => report([String(e)]))}
        >
          Clear
        </ConfirmButton>
      </Row>
      {status && (
        <>
          <Row label="Data folder"><span className="path">{status.data_folder}</span></Row>
          <Row label="Version">{status.version}</Row>
        </>
      )}
      <p className="hint">
        Perch sends nothing over the network itself. Web searches open in your browser, and workflow scripts can do
        whatever they are written to do.
      </p>
    </>
  );
}
