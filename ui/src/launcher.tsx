import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { get, on, type Item, type Verb } from "./api";
import { ItemIcon, Symbol } from "./icons";

const verbNames: Record<Verb, string> = {
  open: "Open", run_as_admin: "Run as administrator", reveal: "Show in Explorer", copy_path: "Copy path",
  copy_url: "Copy address", paste: "Paste", copy: "Copy to clipboard", delete: "Delete", run: "Run",
};

export function Launcher() {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<Item[]>([]);
  const [selected, setSelected] = useState(0);
  const [verbs, setVerbs] = useState<Verb[] | null>(null);
  const [verb, setVerb] = useState(0);
  const [working, setWorking] = useState(false);
  const [message, setMessage] = useState("");
  /** Increases with every change; answers to older requests are ignored. */
  const request = useRef(0);
  /** Enter was pressed before the results for the current text had arrived. */
  const enterWaiting = useRef(false);
  const settled = useRef(true);
  const past = useRef<{ queries: string[]; index: number }>({ queries: [], index: -1 });
  const input = useRef<HTMLInputElement>(null);
  const panel = useRef<HTMLDivElement>(null);

  const change = useCallback((next: string) => {
    setQuery(next);
    void search(next);
  }, []);

  async function execute(text: string, item: Item, chosen: Verb | null) {
    try {
      const effect = await get("execute", { query: text, id: item.id, verb: chosen });
      setVerbs(null);
      if (effect.kind === "set_query") change(effect.value);
      else if (effect.kind === "refresh") void search(text);
    } catch (e) {
      setMessage(String(e));
    }
  }

  async function search(text: string) {
    const id = ++request.current;
    settled.current = false;
    enterWaiting.current = false;
    setVerbs(null);
    const show = (found: Item[]) => {
      setItems(found);
      setSelected(0);
      setWorking(false);
      settled.current = true;
      if (enterWaiting.current && found[0]) void execute(text, found[0], null);
      enterWaiting.current = false;
    };
    try {
      const results = await get("search", { query: text });
      if (id !== request.current) return;
      setMessage("");
      if (results.script_delay === null) return show(results.items);
      setWorking(true);
      await new Promise((done) => setTimeout(done, results.script_delay!));
      if (id !== request.current) return;
      const found = await get("run_script_filter", { query: text });
      if (id === request.current && found) show(found);
    } catch (e) {
      if (id !== request.current) return;
      show([]);
      setMessage(String(e));
    }
  }

  useEffect(
    () =>
      on("launcher-shown", () => {
        past.current = { queries: [], index: -1 };
        change("");
        input.current?.focus();
      }),
    [change],
  );

  // The window is exactly as tall as its contents.
  useLayoutEffect(() => {
    const element = panel.current!;
    const observer = new ResizeObserver(() => {
      get("resize_launcher", { height: element.offsetHeight }).catch(console.error);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    document.getElementById(verbs ? `verb-${verb}` : `item-${selected}`)?.scrollIntoView({ block: "nearest" });
  }, [selected, verb, verbs]);

  async function recall(step: number) {
    const history = past.current;
    if (history.index < 0) history.queries = await get("query_history");
    const index = Math.min(history.index + step, history.queries.length - 1);
    history.index = index;
    change(index < 0 ? "" : history.queries[index]);
  }

  async function showVerbs(item: Item) {
    try {
      const available = await get("verbs", { id: item.id });
      if (available.length) {
        setVerbs(available);
        setVerb(0);
      }
    } catch (e) {
      setMessage(String(e));
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.nativeEvent.isComposing) return;
    const item = items[selected];
    const move = (step: number) => {
      const wrap = (now: number, length: number) => (length ? (now + step + length) % length : 0);
      if (verbs) setVerb((v) => wrap(v, verbs.length));
      else setSelected((s) => wrap(s, items.length));
    };
    const digit = event.ctrlKey && /^[1-9]$/.test(event.key) ? Number(event.key) - 1 : -1;
    if (event.key === "ArrowDown") {
      if (past.current.index >= 0 && !verbs && !items.length) void recall(-1);
      else move(1);
    } else if (event.key === "ArrowUp") {
      // From the first result, Up walks back through past searches.
      if (!verbs && selected === 0 && (query === "" || past.current.index >= 0)) void recall(1);
      else move(-1);
    } else if (event.key === "Enter") {
      if (!settled.current) enterWaiting.current = true;
      else if (item) void execute(query, item, verbs ? verbs[verb] : null);
    } else if (event.key === "Tab") {
      if (verbs) setVerbs(null);
      else if (item && settled.current) void showVerbs(item);
    } else if (event.key === "Escape") {
      if (verbs) setVerbs(null);
      else void get("hide_launcher");
    } else if (digit >= 0) {
      if (items[digit] && settled.current) void execute(query, items[digit], null);
    } else {
      return;
    }
    event.preventDefault();
  }

  const active = verbs ? `verb-${verb}` : items.length ? `item-${selected}` : undefined;
  return (
    <div className="launcher" ref={panel} onKeyDown={onKeyDown}>
      <div className="field">
        <Symbol name="search" />
        <input
          ref={input}
          autoFocus
          value={query}
          onChange={(e) => {
            past.current.index = -1;
            change(e.target.value);
          }}
          onBlur={() => requestAnimationFrame(() => input.current?.focus())}
          placeholder="Search apps, or start with a space for files"
          spellCheck={false}
          autoComplete="off"
          role="combobox"
          aria-label="Search"
          aria-expanded={items.length > 0}
          aria-controls="results"
          aria-activedescendant={active}
        />
        {working && <span className="working" role="status">Working…</span>}
      </div>
      {message && <p className="message" role="alert">{message}</p>}
      {verbs ? (
        <ul className="results" id="results" role="listbox" aria-label={`Actions for ${items[selected].title}`}>
          {verbs.map((v, i) => (
            <li
              key={v} id={`verb-${i}`} role="option" aria-selected={i === verb} className="verb"
              onMouseMove={() => setVerb(i)}
              onClick={() => void execute(query, items[selected], v)}
            >
              <span className="title">{verbNames[v]}</span>
              {i === 0 && <span className="subtitle">{items[selected].title}</span>}
            </li>
          ))}
        </ul>
      ) : (
        items.length > 0 && (
          <ul className="results" id="results" role="listbox" aria-label="Results">
            {items.map((item, i) => (
              <li
                key={item.id} id={`item-${i}`} role="option" aria-selected={i === selected}
                onMouseMove={() => setSelected(i)}
                onClick={() => void execute(query, item, null)}
              >
                <ItemIcon icon={item.icon} id={item.id} />
                <span className="lines">
                  <span className="title">{item.title}</span>
                  <span className="subtitle">{item.subtitle}</span>
                </span>
                {i === selected ? <kbd>Tab</kbd> : i < 9 && <kbd>Ctrl {i + 1}</kbd>}
              </li>
            ))}
          </ul>
        )
      )}
    </div>
  );
}
