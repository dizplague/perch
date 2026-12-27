import { useEffect, useState } from "react";
import { get, type Icon } from "./api";

const paths: Record<string, string> = {
  app: "M4 5h16v14H4zM4 9h16",
  settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
  file: "M6 3h8l4 4v14H6zM14 3v4h4",
  files: "M8 3h7l4 4v10H8zM5 7v14h10",
  text: "M5 6h14M5 11h14M5 16h9",
  snippet: "M8 4H5v16h3M16 4h3v16h-3M10 12h4",
  workflow: "M4 5h6v5H4zM14 14h6v5h-6zM7 10v6.500h7",
  web: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c-5 5-5 13 0 18M12 3c5 5 5 13 0 18",
  bookmark: "M7 4h10v16l-5-4-5 4z",
  search: "M11 5a6 6 0 1 0 0 12a6 6 0 1 0 0-12M15.500 15.500L20 20",
};

export function Symbol({ name }: { name: string }) {
  return (
    <svg className="symbol" viewBox="0 0 24 24" aria-hidden="true">
      <path d={paths[name] ?? paths.file} />
    </svg>
  );
}

const loaded = new Map<string, Promise<string | null>>();

/** Object URL for an app or file icon. The most recent 300 are kept. */
function load(target: string): Promise<string | null> {
  let icon = loaded.get(target);
  if (!icon) {
    icon = get("icon", { target }).then(
      (png) => (png.byteLength ? URL.createObjectURL(new Blob([png], { type: "image/png" })) : null),
      () => null,
    );
    loaded.set(target, icon);
    if (loaded.size > 300) {
      const [oldest, url] = loaded.entries().next().value!;
      loaded.delete(oldest);
      void url.then((u) => u && URL.revokeObjectURL(u));
    }
  }
  return icon;
}

export function ItemIcon({ icon, id }: { icon: Icon; id: string }) {
  const [url, setUrl] = useState<string | null>(null);
  const target = icon.kind === "target" ? icon.value : null;
  useEffect(() => {
    let current = true;
    setUrl(null);
    if (target) void load(target).then((u) => current && setUrl(u));
    return () => {
      current = false;
    };
  }, [target]);
  if (url) return <img src={url} alt="" />;
  return <Symbol name={icon.kind === "symbol" ? icon.value : id.startsWith("app:") ? "app" : "file"} />;
}
