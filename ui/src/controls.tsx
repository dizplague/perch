import { useEffect, useId, useState, type KeyboardEvent, type ReactNode } from "react";

export function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="row">
      <div>
        <div className="label">{label}</div>
        {hint && <div className="hint">{hint}</div>}
      </div>
      <div className="control">{children}</div>
    </div>
  );
}

export function Toggle(props: { label: string; hint?: ReactNode; value: boolean; onChange: (value: boolean) => void }) {
  const id = useId();
  return (
    <label className="row" htmlFor={id}>
      <div>
        <div className="label">{props.label}</div>
        {props.hint && <div className="hint">{props.hint}</div>}
      </div>
      <input
        id={id} type="checkbox" role="switch" className="switch" checked={props.value}
        onChange={(e) => props.onChange(e.target.checked)}
      />
    </label>
  );
}

export function Select<T extends string>(props: {
  label: string; value: T; options: [T, string][]; onChange: (value: T) => void;
}) {
  return (
    <select aria-label={props.label} value={props.value} onChange={(e) => props.onChange(e.target.value as T)}>
      {props.options.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
    </select>
  );
}

/** Keeps edits local and reports them when the user leaves the field. */
export function TextField(props: {
  label: string; value: string; onCommit: (value: string) => void;
  placeholder?: string; lines?: number; code?: boolean;
}) {
  const [text, setText] = useState(props.value);
  useEffect(() => setText(props.value), [props.value]);
  const shared = {
    "aria-label": props.label, placeholder: props.placeholder, value: text, spellCheck: false,
    className: props.code ? "code" : undefined,
    onBlur: () => text !== props.value && props.onCommit(text),
  };
  return props.lines ? (
    <textarea {...shared} rows={props.lines} onChange={(e) => setText(e.target.value)} />
  ) : (
    <input
      {...shared} type="text" onChange={(e) => setText(e.target.value)}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
  );
}

const namedKeys: Record<string, string> = {
  " ": "Space", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
};

/** Records a shortcut by pressing it. */
export function ShortcutField({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const [recording, setRecording] = useState(false);
  function onKeyDown(event: KeyboardEvent) {
    if (!recording) return;
    event.preventDefault();
    if (event.key === "Escape") return setRecording(false);
    // `code` names the physical key, so that Shift+1 is recorded as 1 and not as "!".
    const code = event.code.replace(/^(Key|Digit)/, "");
    const key = /^([A-Z0-9]|F\d{1,2}|Space|Enter|Tab|Home|End|PageUp|PageDown|Insert|Delete)$/.test(code)
      ? code
      : namedKeys[event.key];
    if (!key) return;
    const modifiers = [
      event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && "Super",
    ].filter(Boolean);
    // A plain key would stop working in every other program.
    if (!modifiers.length && !/^F\d/.test(key)) return;
    setRecording(false);
    onChange([...modifiers, key].join("+"));
  }
  return (
    <button
      type="button" className="shortcut" aria-label={`Shortcut: ${value || "none"}. Activate to change`}
      onClick={() => setRecording(true)} onBlur={() => setRecording(false)} onKeyDown={onKeyDown}
    >
      {recording ? "Press a shortcut" : value || "Not set"}
    </button>
  );
}

/** Asks again in place before doing something that cannot be undone. */
export function ConfirmButton({ children, question, onConfirm }: {
  children: string; question: string; onConfirm: () => void;
}) {
  const [asking, setAsking] = useState(false);
  if (!asking) return <button type="button" onClick={() => setAsking(true)}>{children}</button>;
  return (
    <span className="confirm">
      {question}
      <button type="button" className="danger" onClick={() => { setAsking(false); onConfirm(); }}>{children}</button>
      <button type="button" autoFocus onClick={() => setAsking(false)}>Cancel</button>
    </span>
  );
}
