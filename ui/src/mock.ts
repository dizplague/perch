import type { Item, Settings, Snippet, Workflow } from "./api";

const item = (id: string, title: string, subtitle: string, symbol: string): Item => ({
  id, title, subtitle, icon: { kind: "symbol", value: symbol },
});
const items = [
  item("1", "Notepad", "App", "app"),
  item("2", "Notifications", "Windows Settings", "settings"),
  item("3", "Notes on the quarterly plan.docx", "C:\\Users\\Sam\\Documents\\Planning", "file"),
  item("4", "Note to self", "Quick notes", "workflow"),
  item("5", "Notion – the all-in-one workspace", "https://www.notion.so/", "bookmark"),
];
let settings: Settings = {
  hotkey: "Alt+Space", double_tap: "off", launch_at_login: false, theme: "system", accent: "#0F766E",
  file_folders: ["C:\\Users\\Sam\\Desktop", "C:\\Users\\Sam\\Documents"], search_bookmarks: true,
  web_searches: [{ keyword: "g", name: "Google", url: "https://www.google.com/search?q={query}", fallback: true }],
  clipboard: {
    text: false, images: false, files: false, text_retention: "7d", image_retention: "1d",
    file_retention: "1d", ignore_concealed: true, ignored_apps: ["Bitwarden.exe"],
  },
  expand_snippets: false, restore_clipboard: true, onboarded: true,
};
let snippets: Snippet[] = [{ id: 1, name: "Email address", keyword: ";mail", content: "sam@example.com" }];
let workflows: Workflow[] = [];

/** Sample answers for developing the interface in a browser. */
export function mock(command: string, args: any): unknown {
  switch (command) {
    case "search": {
      const q: string = args.query.trim().toLowerCase();
      return { items: q ? items.filter((i) => i.title.toLowerCase().includes(q)) : [], script_delay: null };
    }
    case "verbs": return ["open", "reveal", "copy_path"];
    case "execute": return { kind: "refresh" };
    case "query_history": return ["notes", "display"];
    case "icon": return new ArrayBuffer(0);
    case "get_settings": return settings;
    case "save_settings": settings = args.settings; return [];
    case "pick_folder": return "C:\\Work";
    case "status": return { version: "0.1.0", windows: true, indexing: false, files: 48213, data_folder: "C:\\Users\\Sam\\AppData\\Roaming\\app.perch.launcher" };
    case "list_snippets": return snippets;
    case "save_snippet": {
      if (!args.snippet.name) throw "A snippet needs a name and some text.";
      const id = args.snippet.id || Date.now();
      snippets = [...snippets.filter((s) => s.id !== id), { ...args.snippet, id }];
      return id;
    }
    case "delete_snippet": snippets = snippets.filter((s) => s.id !== args.id); return null;
    case "list_workflows": return workflows;
    case "save_workflow": {
      const id = args.workflow.id || `wf-${Date.now()}`;
      workflows = [...workflows.filter((w) => w.id !== id), { ...args.workflow, id }];
      return { id, problems: [] };
    }
    case "delete_workflow": workflows = workflows.filter((w) => w.id !== args.id); return null;
    default: return null;
  }
}
