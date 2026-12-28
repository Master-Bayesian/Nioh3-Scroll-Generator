import { useLayoutEffect, useSyncExternalStore } from "react";
import type { ReviewOwner } from "../desktop/src/save-session";
import { localize, useUiLocale } from "./presentation";
import { saveSession } from "./save-workspace";
import { subscribeLoadouts, unsavedLoadouts } from "./loadout-drafts";

// One mounted editor per owner. A new input invalidates consent given for an
// older draft, even when both are dirty. Save plans still belong to SaveSession.
const drafts = new Map<ReviewOwner, symbol>();
const listeners = new Set<() => void>();
const notify = () => listeners.forEach(listener => listener());
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  const unsubscribe = saveSession?.subscribe(listener);
  const unsubscribeLoadouts = subscribeLoadouts(listener);
  return () => { listeners.delete(listener); unsubscribe?.(); unsubscribeLoadouts(); };
};
const allOwners: ReviewOwner[] = ["character", "loadout", "backups", "jade", "cart", "scroll"];
export const equipmentOwners: ReviewOwner[] = ["character", "loadout"];

export function useReviewDraft(owner: ReviewOwner, dirty: boolean, revision: unknown) {
  useLayoutEffect(() => {
    if (!dirty) return;
    const token = Symbol(owner);
    drafts.set(owner, token);
    notify();
    return () => {
      if (drafts.get(owner) === token) { drafts.delete(owner); notify(); }
    };
  }, [owner, dirty, revision]);
}

const needsCloseReview = () => !!unsavedLoadouts() || drafts.size > 0 || !!saveSession?.getReview() ||
  !!saveSession?.getSnapshot().preparing;

/** Mirror a single bit for native Alt+F4. A receipt is never a draft. */
export function useCloseReview() {
  const dirty = useSyncExternalStore(subscribe, needsCloseReview);
  const locale = useUiLocale();
  useLayoutEffect(() => {
    void window.review?.setCloseReview?.({ dirty, locale }).catch(error => {
      void window.review.log(String(error)).catch(() => {});
    });
  }, [dirty, locale]);
}

type LeaveScope = readonly ReviewOwner[] | "exit" | "reload";
type Reason = "page" | "exit" | "replace";
let deciding = false;

function ask(reason: Reason): Promise<boolean> {
  return new Promise(resolve => {
    const dialog = document.createElement("dialog");
    dialog.className = "review-departure";
    dialog.setAttribute("aria-labelledby", "departure-question");
    dialog.setAttribute("aria-describedby", "departure-impact");
    const heading = document.createElement("h2");
    heading.id = "departure-question";
    heading.textContent = localize(reason === "exit" ? "放弃未提交的修改并退出？" : "放弃未提交的修改？");
    const impact = document.createElement("p");
    impact.id = "departure-impact";
    impact.textContent = localize(reason === "replace"
      ? "继续会丢失当前编辑的内容。"
      : "继续会丢失未提交的修改。已经提交的操作仍可核对。");
    const actions = document.createElement("footer");
    const stay = document.createElement("button");
    stay.type = "button";
    stay.autofocus = true;
    stay.dataset.action = "keep-editing";
    stay.textContent = localize("继续编辑");
    const discard = document.createElement("button");
    discard.type = "button";
    discard.dataset.action = "discard-unsubmitted";
    discard.textContent = localize(reason === "exit" ? "放弃并退出" : "放弃并继续");
    actions.append(stay, discard);
    dialog.append(heading, impact, actions);
    const trigger = document.activeElement;
    dialog.onclose = () => {
      dialog.remove();
      if (trigger instanceof HTMLElement && trigger.isConnected) trigger.focus({preventScroll: true});
      resolve(dialog.returnValue === "discard");
    };
    stay.onclick = () => dialog.close();
    discard.onclick = () => dialog.close("discard");
    document.body.append(dialog);
    try { dialog.showModal(); stay.focus(); }
    catch { dialog.remove(); resolve(false); }
  });
}

// A field or row switch cannot dispose a separate, already staged review.
export function requestReplacement(dirty: boolean, proceed: () => void) {
  if (deciding) return;
  if (!dirty) { proceed(); return; }
  deciding = true;
  void ask("replace").then(accepted => {
    deciding = false;
    if (accepted) proceed();
  });
}

export function requestDeparture(scope: LeaveScope, proceed: () => void, report: (message: string) => void) {
  if (deciding) return;
  const endsSession = scope === "exit" || scope === "reload";
  const owners = endsSession ? allOwners : scope;
  const preparing = () => {
    const pending = saveSession?.getSnapshot().preparing;
    return pending && owners.includes(pending);
  };
  if (preparing()) {
    report(localize("正在准备修改，请稍后再试。"));
    return;
  }
  const active = () => {
    const review = saveSession?.getReview();
    return review && owners.includes(review.owner) ? review : null;
  };
  const review = active();
  const tokens = owners.map(owner => drafts.get(owner));
  // Local drafts survive a page change. Both reload and exit lose the in-memory copy.
  const localDraft = endsSession ? unsavedLoadouts() : undefined;
  if (!review && !localDraft && !tokens.some(Boolean)) { proceed(); return; }
  deciding = true;
  void (async () => {
    try {
      if (!await ask(scope === "exit" ? "exit" : "page")) return;
      const current = active();
      if (preparing()) {
        report(localize("正在准备修改，请稍后再试。"));
        return;
      }
      if ((endsSession && unsavedLoadouts() !== localDraft) ||
          current?.owner !== review?.owner || current?.planId !== review?.planId ||
          current?.snapshotId !== review?.snapshotId ||
          owners.some((owner,i) => drafts.get(owner) !== tokens[i])) {
        report(localize("修改内容已变化，请重新核对。"));
        return;
      }
      // Reset and close can be refused. Preserve drafts until the session ends.
      // On page changes, withdraw only the reviewed, unsubmitted plan.
      if (!endsSession && review &&
          (!await saveSession!.discardIfOwned(review.planId, review.snapshotId) ||
            preparing() || active() ||
            owners.some((owner,i) => drafts.has(owner) && drafts.get(owner) !== tokens[i]))) {
        report(localize("修改内容已变化，请重新核对。"));
        return;
      }
      proceed();
    } catch {
      report(localize("未能取消核对计划。没有提交写入，请重试取消。"));
    } finally {
      deciding = false;
    }
  })();
}
