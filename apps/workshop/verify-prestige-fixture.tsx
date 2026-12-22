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

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(<PlayerEditor />);
}
