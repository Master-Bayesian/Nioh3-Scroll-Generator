import { useLayoutEffect, useRef, useState } from "react";

type Section = "game" | "about";
type Root = "language" | "settings";
export type ShellMenu =
  | { root: "language"; page: "language" }
  | { root: "settings"; page: "settings" | Section }
  | { root: "installation"; page: "game" };

export function backFromMenu(menu: ShellMenu): ShellMenu | null {
  return menu.root === "settings" && menu.page !== "settings"
    ? { root: "settings", page: "settings" } : null;
}

export function fitShellMenu(width: number, height: number, menuWidth: number,
  anchor: Pick<DOMRect, "bottom" | "right">) {
  const inset = 12;
  const greatestRight = Math.max(inset, width - menuWidth - inset);
  const right = Math.max(inset, Math.min(greatestRight, width - anchor.right));
  const top = Math.max(inset, Math.min(anchor.bottom + 8, height - inset - 300));
  return { top, right };
}

export function useShellMenu(reloading: boolean) {
  const [menu, show] = useState<ShellMenu | null>(null);
  const trigger = useRef<HTMLElement | null>(null);
  const panel = useRef<HTMLElement>(null);
  const resume = useRef<Section | null>(null);
  const dismiss = () => {
    if (reloading) return;
    resume.current = null;
    show(null);
  };
  const toggle = (root: Root | "installation", button: HTMLElement) => {
    if (reloading) return;
    if (menu?.root === root && trigger.current === button) { dismiss(); return; }
    trigger.current = button;
    resume.current = null;
    switch (root) {
      case "language": show({ root, page: "language" }); break;
      case "settings": show({ root, page: "settings" }); break;
      case "installation": show({ root, page: "game" }); break;
    }
  };
  const inspect = (page: Section) => {
    if (!reloading && menu?.page === "settings") show({ root: "settings", page });
  };
  const back = () => {
    if (!menu || reloading) return;
    const next = backFromMenu(menu);
    if (next && (menu.page === "game" || menu.page === "about")) resume.current = menu.page;
    show(next);
  };

  useLayoutEffect(() => {
    const element = panel.current;
    const button = trigger.current;
    if (!menu) {
      if (button?.isConnected && !document.querySelector("dialog[open]")) button.focus({ preventScroll: true });
      trigger.current = null;
      return;
    }
    if (!element || !button) return;
    const align = () => {
      if (!button.isConnected) return;
      const position = fitShellMenu(window.innerWidth, window.innerHeight, element.offsetWidth, button.getBoundingClientRect());
      element.style.setProperty("--popup-top", position.top + "px");
      element.style.setProperty("--popup-right", position.right + "px");
    };
    align();
    const sizing = new ResizeObserver(align);
    sizing.observe(button);
    sizing.observe(element);
    if (button.parentElement) sizing.observe(button.parentElement);
    const header = button.closest("header");
    if (header) sizing.observe(header);
    window.addEventListener("resize", align);
    window.addEventListener("scroll", align, true);

    const target = resume.current === "about" ? "[data-action=open-about]"
      : resume.current === "game" ? "[data-action=open-game-installation]"
      : menu.page === "language" ? ".current-language" : ".menu-back";
    resume.current = null;
    element.scrollTop = 0;
    const focus = element.querySelector<HTMLElement>(target) ?? element;
    focus.focus({ preventScroll: true });
    if (focus !== element) focus.scrollIntoView({ block: "nearest" });
    return () => {
      sizing.disconnect();
      window.removeEventListener("resize", align);
      window.removeEventListener("scroll", align, true);
    };
  }, [menu]);

  useLayoutEffect(() => {
    if (!menu) return;
    const keydown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || document.querySelector("dialog[open]")) return;
      if (event.key === "Escape") {
        if (!event.repeat) { event.preventDefault(); back(); }
        return;
      }
      const element = panel.current;
      if (event.key !== "Tab" || !element) return;
      const controls = Array.from(element.querySelectorAll<HTMLElement>(
        "button:enabled, a[href], input:enabled, select:enabled, textarea:enabled, summary, [tabindex='0']",
      )).filter(control => control.tabIndex >= 0 && control.getClientRects().length);
      const first = controls[0] ?? element;
      const last = controls[controls.length - 1] ?? element;
      if (!element.contains(document.activeElement) || document.activeElement === element ||
          document.activeElement === (event.shiftKey ? first : last)) {
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
      }
    };
    window.addEventListener("keydown", keydown);
    return () => window.removeEventListener("keydown", keydown);
  }, [menu, reloading]);

  return { popup: menu?.page, root: menu?.root, panel, toggle, dismiss, back, inspect };
}
