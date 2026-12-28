/** What the game calls each value of the save's difficulty field. */
const JOURNEYS = ["一周目", "二周目", "三周目", "四周目"] as const;

/** The data tables carry a fifth row the game has not been seen to use. */
export const UNCONFIRMED_JOURNEY = "五周目（未确认）";

export function journeyLabel(difficulty: number): string {
  return JOURNEYS[difficulty - 1] ?? UNCONFIRMED_JOURNEY;
}

/** Scroll searches number Calamity Scrolls 5, though they drop in the fourth playthrough. */
export function scrollJourneyLabel(ng: number): string {
  return ng === 5 ? "四周目 · 战界绘卷" : journeyLabel(ng);
}
