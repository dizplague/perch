import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { get, on } from "./api";
import { Launcher } from "./launcher";
import { SettingsView } from "./settings";
import "./styles.css";

const isSettings = new URLSearchParams(location.search).get("view") === "settings";

async function applyTheme() {
  const settings = await get("get_settings");
  document.documentElement.dataset.theme = settings.theme;
  document.documentElement.style.setProperty("--accent", settings.accent);
}

document.documentElement.dataset.view = isSettings ? "settings" : "launcher";
applyTheme().catch(console.error);
on("settings-changed", () => void applyTheme().catch(console.error));

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isSettings ? <SettingsView /> : <Launcher />}</StrictMode>,
);
