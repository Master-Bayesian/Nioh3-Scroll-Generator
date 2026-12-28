import React, { useRef } from "react";
import type { Sample } from "./model";

/** Cards visible behind the front one. */
const BEHIND = 3;
/** Movement that separates a drag from a click, and one that turns the card. */
const DRAG_START = 6;
const TURN = 60;

interface Drag {
  pointer: number;
  x: number;
  y: number;
  moved: boolean;
}

/**
 * Results as a stack of cards: the current one in front and whole, the next
 * ones peeking out behind it. Turning a card slides the front one away.
 */
export function ResultDeck({ results, index, onIndex, front, children }: {
  results: Sample[];
  index: number;
  onIndex: (index: number) => void;
  /** Receives the element of the front card. */
  front: React.Ref<HTMLDivElement>;
  children: (sample: Sample, current: boolean) => React.ReactNode;
}) {
  const deck = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  const suppressClick = useRef(false);
  const last = results.length - 1;

  function show(offset: number) {
    deck.current?.style.setProperty("--drag", String(offset));
  }
  function move(event: React.PointerEvent) {
    const active = drag.current;
    if (!active || active.pointer !== event.pointerId || !deck.current) return;
    const x = event.clientX - active.x;
    if (!active.moved) {
      const y = event.clientY - active.y;
      if (Math.abs(x) < DRAG_START && Math.abs(y) < DRAG_START) return;
      // A mostly vertical movement is not a turn.
      if (Math.abs(y) > Math.abs(x)) { drag.current = null; return; }
      active.moved = true;
      deck.current.setPointerCapture(event.pointerId);
      deck.current.classList.add("is-dragging");
    }
    const offset = -x / deck.current.clientWidth;
    const limited = Math.max(-1, Math.min(1, offset));
    // At either end the card gives a little and springs back.
    show((index === 0 && limited < 0) || (index === last && limited > 0) ? limited * .15 : limited);
  }
  function release(event: React.PointerEvent, cancelled = false) {
    const active = drag.current;
    if (!active || active.pointer !== event.pointerId) return;
    drag.current = null;
    if (!active.moved) return;
    deck.current?.classList.remove("is-dragging");
    show(0);
    // The browser reports the click right after this event.
    suppressClick.current = true;
    setTimeout(() => { suppressClick.current = false; }, 0);
    const x = event.clientX - active.x;
    if (!cancelled && Math.abs(x) >= TURN) onIndex(Math.max(0, Math.min(last, index + (x < 0 ? 1 : -1))));
  }

  return (
    <div
      ref={deck}
      className="result-deck"
      style={{ "--behind": Math.min(BEHIND, last) } as React.CSSProperties}
      onPointerDown={(event) => {
        if (event.button !== 0 || !event.isPrimary) return;
        drag.current = { pointer: event.pointerId, x: event.clientX, y: event.clientY, moved: false };
      }}
      onPointerMove={move}
      onPointerUp={release}
      onPointerCancel={(event) => release(event, true)}
      onClickCapture={(event) => {
        if (!suppressClick.current) return;
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      {results.map((sample, i) => {
        const distance = i - index;
        // One more on each side stays mounted so it can slide in.
        if (distance < -1 || distance > BEHIND + 1) return null;
        const current = distance === 0;
        return (
          <div
            key={sample.seed}
            className={"deck-card" + (current ? " result-detail" : distance < 0 ? " is-past" : "")}
            ref={current ? front : undefined}
            style={{ "--distance": distance, zIndex: BEHIND + 2 - distance } as React.CSSProperties}
          >
            {current ? children(sample, true) : <>
              <div className="deck-content" inert>{children(sample, false)}</div>
              {distance > 0 && distance <= BEHIND && (
                <button type="button" className="deck-pick" aria-label={"选择绘卷" + (i + 1)} onClick={() => onIndex(i)}>
                  <span aria-hidden="true">{i + 1}</span>
                </button>
              )}
            </>}
          </div>
        );
      })}
    </div>
  );
}
