import { useLayoutEffect, useRef } from "react";

/**
 * Give the navigation its own centred row whenever the brand, navigation and
 * tools do not fit on one. Their widths depend on language and font scale, so
 * the bar is measured instead of guessed from a viewport breakpoint.
 */
export function useTopbarLayout() {
  const topbar = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const bar = topbar.current;
    const navigation = bar?.querySelector<HTMLElement>(":scope > .nav");
    const tools = bar?.querySelector<HTMLElement>(":scope > .toplinks");
    const brand = bar?.querySelector<HTMLElement>(":scope > .brand");
    if (!bar || !brand || !navigation || !tools) return;
    const row = [brand, navigation, tools];
    let measured = "";
    const arrange = () => {
      const widths = [bar.clientWidth, navigation.scrollWidth, tools.scrollWidth].join();
      if (widths === measured) return;
      bar.dataset.layout = "single";
      const lowestTop = Math.max(...row.map((element) => element.offsetTop));
      const highestBottom = Math.min(...row.map((element) => element.offsetTop + element.offsetHeight));
      if (lowestTop >= highestBottom) bar.dataset.layout = "stacked";
      measured = widths;
    };
    const observer = new ResizeObserver(arrange);
    for (const element of [bar, navigation, tools]) observer.observe(element);
    arrange();
    return () => observer.disconnect();
  }, []);
  return topbar;
}
