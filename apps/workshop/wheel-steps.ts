/** One notch of a mouse wheel in a Chromium page, in CSS pixels. */
const NOTCH = 100;
/** Travel after which small touchpad or slow-wheel movement counts as a step. */
const THRESHOLD = 30;
/** A pause this long starts a new gesture. */
const PAUSE_MS = 250;

/**
 * Turns wheel travel into whole steps without a time limit, so a fast spin
 * moves as many items as it has notches. Small movements add up to one step.
 */
export function wheelSteps(): (deltaY: number, at: number) => number {
  let travel = 0;
  let last = -Infinity;
  return (deltaY, at) => {
    if (at - last > PAUSE_MS || Math.sign(deltaY) !== Math.sign(travel)) travel = 0;
    last = at;
    travel += deltaY;
    if (Math.abs(travel) < THRESHOLD) return 0;
    const steps = Math.sign(travel) * Math.max(1, Math.round(Math.abs(travel) / NOTCH));
    travel = 0;
    return steps;
  };
}
