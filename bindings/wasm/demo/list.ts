// What the page asks of the module. It has no part of the browser, so the
// test runs it in Node.
import { Occura, OccuraError, type Schedule } from "../js/occura.js";

/** The inputs of one list. */
export interface Ask {
  format: string;
  text: string;
  /** The start of an `rrule-value`. */
  start: string | null;
  zone: string | null;
  policy: string | null;
  /** The first instant that can be listed. */
  from: bigint;
}

export interface List {
  items: bigint[];
  /** Why there are no more: a status with its reason. Null if the list is cut. */
  end: string | null;
}

/** The policies of docs/host.md, and none for the default of the format. */
export const POLICIES: readonly (string | null)[] = [
  null,
  "pre-transition",
  "literal-clock",
  "skip-later",
  "reject",
  "pre-transition-elapsed",
  "literal-clock-elapsed",
];

/** Whether the list has every occurrence, so that what it lacks is none. */
export const complete = ({ end }: List): boolean => end === "exhausted" || end === "known-empty";

/**
 * Whether `other` is known to lack an instant. A list that was cut or stopped
 * at a fault says nothing about what follows its last item.
 */
export function lacks(other: List, instant: bigint): boolean {
  const last = other.items.at(-1);
  const known = complete(other) || (last !== undefined && instant <= last);
  return known && !other.items.includes(instant);
}

/** 0001-01-01T00:00:00Z. No instant is before it, so no `next` finds it. */
const FIRST = -62_135_596_800n;

/** The first `most` occurrences. Bad input ends the list and never throws. */
export function list(occura: Occura, ask: Ask, most: number): List {
  const items: bigint[] = [];
  let schedule: Schedule | undefined;
  try {
    schedule = occura.open(ask.format, ask.text, ask);
    let after = ask.from - 1n;
    if (ask.from === FIRST) {
      after = FIRST;
      if (schedule.matches(FIRST)) items.push(FIRST);
    }
    while (items.length < most) {
      const next = schedule.next(after);
      if (typeof next === "string") return { items, end: next };
      items.push(next);
      after = next;
    }
    return { items, end: null };
  } catch (error) {
    // The message of any other error is not a status, but still says why.
    const end = error instanceof OccuraError ? error.message : `not asked: ${String(error)}`;
    return { items, end };
  } finally {
    schedule?.close();
  }
}

/** The README's "every 30 minutes, six times" over the change of March 2024. */
export const CHANGE: Omit<Ask, "policy"> = {
  format: "rrule-value",
  text: "FREQ=MINUTELY;INTERVAL=30;COUNT=6",
  start: "20240310T010000",
  zone: "America/New_York",
  from: 1_710_028_800n, // 2024-03-10T00:00:00Z
};

/** A month and a weekday, which the dialects combine in two ways or refuse. */
export const DIALECTS: Omit<Ask, "format" | "policy"> = {
  text: "0 0 * 2 1",
  start: null,
  zone: null,
  from: 1_735_689_600n, // 2025-01-01T00:00:00Z
};

/** The first example: each named policy with its list. */
export function byPolicy(occura: Occura): [policy: string, list: List][] {
  const named = POLICIES.filter((policy) => policy !== null);
  return named.map((policy) => [policy, list(occura, { ...CHANGE, policy }, 10)]);
}

/** The second example: each cron format with its list. */
export function byDialect(occura: Occura): [format: string, list: List][] {
  const formats = Object.keys(occura.versions().profiles).filter((f) => f.startsWith("cron-"));
  return formats.map((format) => [format, list(occura, { ...DIALECTS, format, policy: null }, 6)]);
}
