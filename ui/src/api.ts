import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Icon = { kind: "target" | "symbol"; value: string };
export type Item = { id: string; title: string; subtitle: string; icon: Icon };
export type Results = { items: Item[]; script_delay: number | null };
export type Verb =
  | "open" | "run_as_admin" | "reveal" | "copy_path" | "copy_url" | "paste" | "copy" | "delete" | "run";
export type Effect =
  | { kind: "hide" | "refresh" | "open_settings" }
  | { kind: "set_query"; value: string };

export type Retention = "1d" | "7d" | "28d" | "84d";
export type WebSearch = { keyword: string; name: string; url: string; fallback: boolean };
export type ClipboardSettings = {
  text: boolean; images: boolean; files: boolean;
  text_retention: Retention; image_retention: Retention; file_retention: Retention;
  ignore_concealed: boolean; ignored_apps: string[];
};
export type Settings = {
  hotkey: string;
  double_tap: "off" | "ctrl" | "shift" | "alt";
  launch_at_login: boolean;
  theme: "system" | "light" | "dark";
  accent: string;
  file_folders: string[];
  search_bookmarks: boolean;
  web_searches: WebSearch[];
  clipboard: ClipboardSettings;
  expand_snippets: boolean;
  restore_clipboard: boolean;
  onboarded: boolean;
};
export type Status = {
  version: string; windows: boolean; indexing: boolean; files: number; data_folder: string;
};
export type Snippet = { id: number; name: string; keyword: string; content: string };

export type Script = {
  interpreter: "power_shell" | "cmd" | "python" | "node" | "bash";
  source: string;
  timeout_seconds: number;
};
export type ListItem = { title: string; subtitle: string; arg: string };
export type Trigger =
  | { type: "keyword"; keyword: string; title: string; subtitle: string; argument: "none" | "optional" | "required" }
  | { type: "hotkey"; shortcut: string }
  | { type: "script_filter"; keyword: string; title: string; script: Script }
  | { type: "list_filter"; keyword: string; title: string; items: ListItem[] };
export type Step =
  | { type: "open_url"; url: string }
  | { type: "open_path"; path: string }
  | { type: "run_script"; script: Script }
  | { type: "transform"; operation: "trim" | "uppercase" | "lowercase" | "url_encode" }
  | { type: "replace"; find: string; with: string }
  | { type: "set_variable"; name: string; value: string }
  | { type: "condition"; left: string; operator: "equals" | "not_equals" | "contains"; right: string }
  | { type: "delay"; milliseconds: number }
  | { type: "copy_text"; text: string; paste: boolean }
  | { type: "notify"; title: string; body: string }
  | { type: "write_file"; path: string; text: string; append: boolean };
export type Flow = { id: string; trigger: Trigger; steps: Step[] };
export type Workflow = {
  id: string; name: string; description: string; enabled: boolean;
  variables: Record<string, string>; flows: Flow[];
};

/** Arguments and result of every Rust command. */
type Commands = {
  search: [{ query: string }, Results];
  run_script_filter: [{ query: string }, Item[] | null];
  verbs: [{ id: string }, Verb[]];
  execute: [{ query: string; id: string; verb: Verb | null }, Effect];
  query_history: [void, string[]];
  icon: [{ target: string }, ArrayBuffer];
  hide_launcher: [void, null];
  resize_launcher: [{ height: number }, null];
  get_settings: [void, Settings];
  save_settings: [{ settings: Settings }, string[]];
  pick_folder: [void, string | null];
  status: [void, Status];
  list_snippets: [void, Snippet[]];
  save_snippet: [{ snippet: Snippet }, number];
  delete_snippet: [{ id: number }, null];
  list_workflows: [void, Workflow[]];
  save_workflow: [{ workflow: Workflow }, { id: string; problems: string[] }];
  delete_workflow: [{ id: string }, null];
  import_workflow: [void, string | null];
  export_workflow: [{ id: string }, boolean];
  clear_clipboard: [void, null];
  clear_learning: [void, null];
};

/** Calls Rust. Rejects with a message that can be shown to the user. */
export async function get<K extends keyof Commands>(
  command: K,
  ...args: Commands[K][0] extends void ? [] : [Commands[K][0]]
): Promise<Commands[K][1]> {
  // In a plain browser there is no Rust side; sample data allows working on the design.
  if (import.meta.env.DEV && !isTauri()) {
    const { mock } = await import("./mock");
    return mock(command, args[0]) as Commands[K][1];
  }
  return invoke(command, args[0] as Record<string, unknown> | undefined);
}

/** Listens for an event from Rust. Returns a function that stops listening. */
export function on(event: string, handler: () => void): () => void {
  if (!isTauri()) return () => {};
  const stop = listen(event, handler);
  return () => void stop.then((f) => f());
}
