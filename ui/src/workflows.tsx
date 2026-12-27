import { useCallback, useEffect, useState, type ReactNode } from "react";
import { get, type Flow, type Script, type Step, type Trigger, type Workflow } from "./api";
import { ConfirmButton, Select, ShortcutField } from "./controls";
import type { Report } from "./settings";

const newScript = (): Script => ({ interpreter: "power_shell", source: "", timeout_seconds: 30 });

const triggers: Record<Trigger["type"], [string, () => Trigger]> = {
  keyword: ["Keyword", () => ({ type: "keyword", keyword: "", title: "", subtitle: "", argument: "optional" })],
  hotkey: ["Hotkey", () => ({ type: "hotkey", shortcut: "" })],
  script_filter: ["Script results", () => ({ type: "script_filter", keyword: "", title: "", script: newScript() })],
  list_filter: ["List", () => ({ type: "list_filter", keyword: "", title: "", items: [{ title: "", subtitle: "", arg: "" }] })],
};
const steps: Record<Step["type"], [string, () => Step]> = {
  open_url: ["Open web address", () => ({ type: "open_url", url: "https://" })],
  open_path: ["Open file or folder", () => ({ type: "open_path", path: "" })],
  run_script: ["Run script", () => ({ type: "run_script", script: newScript() })],
  copy_text: ["Copy or paste text", () => ({ type: "copy_text", text: "{query}", paste: false })],
  notify: ["Show notification", () => ({ type: "notify", title: "", body: "{query}" })],
  write_file: ["Write to file", () => ({ type: "write_file", path: "", text: "{query}\n", append: true })],
  transform: ["Change text", () => ({ type: "transform", operation: "trim" })],
  replace: ["Replace text", () => ({ type: "replace", find: "", with: "" })],
  set_variable: ["Set variable", () => ({ type: "set_variable", name: "", value: "{query}" })],
  condition: ["Continue only if", () => ({ type: "condition", left: "{query}", operator: "equals", right: "" })],
  delay: ["Wait", () => ({ type: "delay", milliseconds: 500 })],
};
const names = <T extends string>(all: Record<T, [string, unknown]>) =>
  (Object.keys(all) as T[]).map((key): [T, string] => [key, all[key][0]]);

const newFlow = (): Flow => ({ id: crypto.randomUUID(), trigger: triggers.keyword[1](), steps: [] });

export function Workflows({ report }: { report: Report }) {
  const [all, setAll] = useState<Workflow[]>([]);
  const [draft, setDraft] = useState<Workflow | null>(null);
  const load = useCallback(async () => {
    const list = await get("list_workflows");
    setAll(list);
    return list;
  }, []);
  useEffect(() => void load().catch((e) => report([String(e)])), [load, report]);

  async function attempt(action: () => Promise<string[] | void>) {
    try {
      const problems = await action();
      report(problems ?? []);
      await load();
    } catch (e) {
      report([String(e)]);
    }
  }
  const save = (workflow: Workflow) =>
    attempt(async () => {
      const { problems } = await get("save_workflow", { workflow });
      setDraft(null);
      return problems;
    });
  const importFile = () =>
    attempt(async () => {
      const id = await get("import_workflow");
      if (!id) return;
      const imported = (await load()).find((w) => w.id === id);
      if (imported) setDraft(imported);
      return ["Imported and left off. Check its scripts before you turn it on: they can do anything you can."];
    });

  if (draft) {
    return (
      <Editor
        draft={draft} setDraft={setDraft} save={() => save(draft)} cancel={() => { setDraft(null); report([]); }}
        remove={() => attempt(async () => { await get("delete_workflow", { id: draft.id }); setDraft(null); })}
        exportFile={() => attempt(async () => { await get("export_workflow", { id: draft.id }); })}
      />
    );
  }
  return (
    <>
      <p className="hint">A workflow starts from a keyword or hotkey and runs its steps in order.</p>
      <ul className="list">
        {all.map((w) => (
          <li key={w.id}>
            <span className="grow">
              {w.name}
              {w.description && <span className="hint"> {w.description}</span>}
            </span>
            <button type="button" onClick={() => setDraft(w)}>Edit</button>
            <input
              type="checkbox" role="switch" className="switch" aria-label={`${w.name} is on`} checked={w.enabled}
              onChange={(e) => void save({ ...w, enabled: e.target.checked })}
            />
          </li>
        ))}
      </ul>
      <div className="buttons">
        <button
          type="button"
          onClick={() => setDraft({ id: "", name: "", description: "", enabled: true, variables: {}, flows: [newFlow()] })}
        >
          Add workflow
        </button>
        <button type="button" onClick={importFile}>Import…</button>
      </div>
    </>
  );
}

function Editor(props: {
  draft: Workflow; setDraft: (w: Workflow) => void;
  save: () => void; cancel: () => void; remove: () => void; exportFile: () => void;
}) {
  const { draft, setDraft } = props;
  const setFlow = (index: number, flow: Flow) =>
    setDraft({ ...draft, flows: draft.flows.map((f, i) => (i === index ? flow : f)) });
  // Rows allow a name to be edited letter by letter without merging with another variable.
  const [variables, setVariables] = useState(() => Object.entries(draft.variables));
  const changeVariables = (rows: [string, string][]) => {
    setVariables(rows);
    setDraft({ ...draft, variables: Object.fromEntries(rows.filter(([name]) => name.trim())) });
  };
  return (
    <form className="editor" onSubmit={(e) => { e.preventDefault(); props.save(); }}>
      <Field label="Name"><Text autoFocus value={draft.name} onChange={(name) => setDraft({ ...draft, name })} /></Field>
      <Field label="Description">
        <Text value={draft.description} onChange={(description) => setDraft({ ...draft, description })} />
      </Field>
      <label className="check">
        <input type="checkbox" checked={draft.enabled} onChange={(e) => setDraft({ ...draft, enabled: e.target.checked })} />
        Turned on
      </label>
      <p className="hint">
        In any text you can use {"{query}"}, {"{clipboard}"}, {"{date}"}, {"{time}"} and {"{var:name}"}. A script
        receives the text as its first argument and as PERCH_QUERY; batch files only as PERCH_QUERY.
      </p>
      {draft.flows.map((flow, i) => (
        <FlowEditor
          key={flow.id} flow={flow} onChange={(f) => setFlow(i, f)}
          onRemove={() => setDraft({ ...draft, flows: draft.flows.filter((_, n) => n !== i) })}
        />
      ))}
      <div className="buttons">
        <button type="button" onClick={() => setDraft({ ...draft, flows: [...draft.flows, newFlow()] })}>Add trigger</button>
        <button type="button" onClick={() => changeVariables([...variables, ["", ""]])}>Add variable</button>
      </div>
      {variables.map(([name, value], i) => {
        const set = (row: [string, string]) => changeVariables(variables.map((v, n) => (n === i ? row : v)));
        return (
          <div className="pair" key={i}>
            <Field label="Variable"><Text value={name} onChange={(n) => set([n, value])} /></Field>
            <Field label="Value"><Text value={value} onChange={(v) => set([name, v])} /></Field>
            <button type="button" onClick={() => changeVariables(variables.filter((_, n) => n !== i))}>Remove</button>
          </div>
        );
      })}
      <div className="buttons footer">
        <button type="submit" className="primary">Save workflow</button>
        <button type="button" onClick={props.cancel}>Cancel</button>
        {draft.id && <button type="button" onClick={props.exportFile}>Export…</button>}
        {draft.id && (
          <ConfirmButton question="Delete this workflow and its files?" onConfirm={props.remove}>Delete</ConfirmButton>
        )}
      </div>
    </form>
  );
}

function FlowEditor({ flow, onChange, onRemove }: { flow: Flow; onChange: (f: Flow) => void; onRemove: () => void }) {
  const setStep = (index: number, step: Step) =>
    onChange({ ...flow, steps: flow.steps.map((s, i) => (i === index ? step : s)) });
  const move = (from: number, to: number) => {
    const next = [...flow.steps];
    next.splice(to, 0, ...next.splice(from, 1));
    onChange({ ...flow, steps: next });
  };
  return (
    <section className="flow" aria-label="Trigger and steps">
      <div className="block trigger">
        <header>
          <Select
            label="Trigger" value={flow.trigger.type} options={names(triggers)}
            onChange={(type) => onChange({ ...flow, trigger: triggers[type][1]() })}
          />
          <button type="button" onClick={onRemove}>Remove trigger</button>
        </header>
        <TriggerFields trigger={flow.trigger} onChange={(trigger) => onChange({ ...flow, trigger })} />
      </div>
      {flow.steps.map((step, i) => (
        <div className="block" key={i}>
          <header>
            <strong>{steps[step.type][0]}</strong>
            <button type="button" aria-label="Move up" disabled={i === 0} onClick={() => move(i, i - 1)}>↑</button>
            <button type="button" aria-label="Move down" disabled={i === flow.steps.length - 1} onClick={() => move(i, i + 1)}>↓</button>
            <button type="button" onClick={() => onChange({ ...flow, steps: flow.steps.filter((_, n) => n !== i) })}>Remove</button>
          </header>
          <StepFields step={step} onChange={(s) => setStep(i, s)} />
        </div>
      ))}
      <select
        aria-label="Add step" value=""
        onChange={(e) => onChange({ ...flow, steps: [...flow.steps, steps[e.target.value as Step["type"]][1]()] })}
      >
        <option value="" disabled>Add step…</option>
        {names(steps).map(([type, name]) => <option key={type} value={type}>{name}</option>)}
      </select>
    </section>
  );
}

function TriggerFields({ trigger: t, onChange }: { trigger: Trigger; onChange: (t: Trigger) => void }) {
  if (t.type === "hotkey") {
    return <Field label="Shortcut" plain><ShortcutField value={t.shortcut} onChange={(shortcut) => onChange({ ...t, shortcut })} /></Field>;
  }
  return (
    <>
      <div className="pair">
        <Field label="Keyword"><Text value={t.keyword} onChange={(keyword) => onChange({ ...t, keyword })} /></Field>
        <Field label="Title"><Text value={t.title} onChange={(title) => onChange({ ...t, title })} /></Field>
      </div>
      {t.type === "keyword" && (
        <div className="pair">
          <Field label="Subtitle"><Text value={t.subtitle} onChange={(subtitle) => onChange({ ...t, subtitle })} /></Field>
          <Field label="Text after the keyword" plain>
            <Select
              label="Text after the keyword" value={t.argument} onChange={(argument) => onChange({ ...t, argument })}
              options={[["none", "Not used"], ["optional", "Optional"], ["required", "Required"]]}
            />
          </Field>
        </div>
      )}
      {t.type === "script_filter" && (
        <>
          <ScriptFields script={t.script} onChange={(script) => onChange({ ...t, script })} />
          <p className="hint">Print JSON: {'{"items": [{"title": "…", "subtitle": "…", "arg": "…"}]}'}</p>
        </>
      )}
      {t.type === "list_filter" && (
        <>
          {t.items.map((item, i) => {
            const set = (patch: Partial<typeof item>) =>
              onChange({ ...t, items: t.items.map((x, n) => (n === i ? { ...x, ...patch } : x)) });
            return (
              <div className="pair" key={i}>
                <Field label="Item"><Text value={item.title} onChange={(title) => set({ title })} /></Field>
                <Field label="Value passed on"><Text value={item.arg} onChange={(arg) => set({ arg })} /></Field>
                <button type="button" onClick={() => onChange({ ...t, items: t.items.filter((_, n) => n !== i) })}>Remove</button>
              </div>
            );
          })}
          <button type="button" onClick={() => onChange({ ...t, items: [...t.items, { title: "", subtitle: "", arg: "" }] })}>
            Add item
          </button>
        </>
      )}
    </>
  );
}

function StepFields({ step: s, onChange }: { step: Step; onChange: (s: Step) => void }) {
  switch (s.type) {
    case "open_url":
      return <Field label="Address"><Text value={s.url} onChange={(url) => onChange({ ...s, url })} /></Field>;
    case "open_path":
      return <Field label="Path"><Text value={s.path} onChange={(path) => onChange({ ...s, path })} /></Field>;
    case "run_script":
      return <ScriptFields script={s.script} onChange={(script) => onChange({ ...s, script })} />;
    case "transform":
      return (
        <Select
          label="Change" value={s.operation} onChange={(operation) => onChange({ ...s, operation })}
          options={[["trim", "Remove outer spaces"], ["uppercase", "UPPERCASE"], ["lowercase", "lowercase"], ["url_encode", "Encode for a web address"]]}
        />
      );
    case "replace":
      return (
        <div className="pair">
          <Field label="Find"><Text value={s.find} onChange={(find) => onChange({ ...s, find })} /></Field>
          <Field label="Replace with"><Text value={s.with} onChange={(w) => onChange({ ...s, with: w })} /></Field>
        </div>
      );
    case "set_variable":
      return (
        <div className="pair">
          <Field label="Name"><Text value={s.name} onChange={(name) => onChange({ ...s, name })} /></Field>
          <Field label="Value"><Text value={s.value} onChange={(value) => onChange({ ...s, value })} /></Field>
        </div>
      );
    case "condition":
      return (
        <div className="pair">
          <Field label="Text"><Text value={s.left} onChange={(left) => onChange({ ...s, left })} /></Field>
          <Field label="Comparison" plain>
            <Select
              label="Comparison" value={s.operator} onChange={(operator) => onChange({ ...s, operator })}
              options={[["equals", "is"], ["not_equals", "is not"], ["contains", "contains"]]}
            />
          </Field>
          <Field label="Other text"><Text value={s.right} onChange={(right) => onChange({ ...s, right })} /></Field>
        </div>
      );
    case "delay":
      return (
        <Field label="Milliseconds">
          <input
            type="number" min={0} max={60000} value={s.milliseconds}
            onChange={(e) => onChange({ ...s, milliseconds: Math.max(0, Math.round(Number(e.target.value))) })}
          />
        </Field>
      );
    case "copy_text":
      return (
        <>
          <Field label="Text"><Area value={s.text} onChange={(text) => onChange({ ...s, text })} /></Field>
          <Check label="Paste into the active window" value={s.paste} onChange={(paste) => onChange({ ...s, paste })} />
        </>
      );
    case "notify":
      return (
        <div className="pair">
          <Field label="Title"><Text value={s.title} onChange={(title) => onChange({ ...s, title })} /></Field>
          <Field label="Message"><Text value={s.body} onChange={(body) => onChange({ ...s, body })} /></Field>
        </div>
      );
    case "write_file":
      return (
        <>
          <Field label="File"><Text value={s.path} onChange={(path) => onChange({ ...s, path })} /></Field>
          <Field label="Text"><Area value={s.text} onChange={(text) => onChange({ ...s, text })} /></Field>
          <Check label="Add to the end instead of replacing the file" value={s.append} onChange={(append) => onChange({ ...s, append })} />
        </>
      );
  }
}

function ScriptFields({ script, onChange }: { script: Script; onChange: (s: Script) => void }) {
  return (
    <>
      <div className="pair">
        <Field label="Language" plain>
          <Select
            label="Language" value={script.interpreter} onChange={(interpreter) => onChange({ ...script, interpreter })}
            options={[["power_shell", "PowerShell"], ["cmd", "Batch"], ["python", "Python"], ["node", "Node.js"], ["bash", "Bash"]]}
          />
        </Field>
        <Field label="Stop after (seconds)">
          <input
            type="number" min={1} max={3600} value={script.timeout_seconds}
            onChange={(e) => onChange({ ...script, timeout_seconds: Math.max(1, Math.round(Number(e.target.value))) })}
          />
        </Field>
      </div>
      <Field label="Script"><Area code value={script.source} onChange={(source) => onChange({ ...script, source })} /></Field>
    </>
  );
}

/** `plain` is for controls that already carry their own label. */
function Field({ label, plain, children }: { label: string; plain?: boolean; children: ReactNode }) {
  const Tag = plain ? "div" : "label";
  return <Tag className="stack"><span>{label}</span>{children}</Tag>;
}
type Edit<T> = { value: T; onChange: (value: T) => void };
function Text({ value, onChange, autoFocus }: Edit<string> & { autoFocus?: boolean }) {
  return <input type="text" spellCheck={false} autoFocus={autoFocus} value={value} onChange={(e) => onChange(e.target.value)} />;
}
function Area({ value, onChange, code }: Edit<string> & { code?: boolean }) {
  return (
    <textarea rows={code ? 8 : 3} spellCheck={false} className={code ? "code" : undefined} value={value} onChange={(e) => onChange(e.target.value)} />
  );
}
function Check({ label, value, onChange }: Edit<boolean> & { label: string }) {
  return (
    <label className="check">
      <input type="checkbox" checked={value} onChange={(e) => onChange(e.target.checked)} />
      {label}
    </label>
  );
}
