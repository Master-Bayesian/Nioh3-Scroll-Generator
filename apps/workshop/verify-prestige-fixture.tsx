import React from "react";
import { createRoot } from "react-dom/client";
import { PlayerEditor } from "./PlayerEditor";
import { setUiLocale } from "./presentation";
import "./style.css";
import "./arc.css";

declare global {
  interface Window {
    setLocale: typeof setUiLocale;
  }
}

window.setLocale = setUiLocale;
document.documentElement.dataset.theme = "light";
document.documentElement.dataset.accent = "vermilion";
document.documentElement.dataset.surface = "workshop";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(<PlayerEditor />);
}
