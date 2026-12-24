// Fills in index.html. Everything it shows as a result comes from list.ts.
import { Occura } from "../js/occura.js";
import {
  byDialect, byPolicy, CHANGE, complete, lacks, list, POLICIES, type Ask, type List,
} from "./list.js";

const MOST = 10;
/** The pause in typing, in milliseconds, after which the lists are renewed. */
const PAUSE = 200;

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (found === null) throw new Error(`no element ${id}`);
  return found as T;
}

/** An element with a class and text or children. Text is never read as HTML. */
function make(tag: string, name: string, ...children: (Node | string)[]): HTMLElement {
  const made = document.createElement(tag);
  if (name !== "") made.className = name;
  made.append(...children);
  return made;
}

/** Year 1 to 9999 in ISO 8601 without fractions, as every instant is. */
const utc = (instant: bigint): string =>
  new Date(Number(instant) * 1000).toISOString().replace(".000Z", "Z");

/** The local time by the browser's own zone data, or null if it has none. */
function localTime(zone: string | null): ((instant: bigint) => string) | null {
  if (zone === null) return null;
  try {
    const format = new Intl.DateTimeFormat("en-GB", {
      timeZone: zone, weekday: "short", hour: "2-digit", minute: "2-digit",
      second: "2-digit", hourCycle: "h23", timeZoneName: "longOffset",
    });
    return (instant) => format.format(new Date(Number(instant) * 1000));
  } catch {
    return null;
  }
}

/** `other` marks the instants that it does not have. */
function show(target: HTMLElement, title: string, shown: List, zone: string | null, other?: List) {
  const local = localTime(zone);
  const n = shown.items.length;
  const count = complete(shown)
    ? `${n} instant${n === 1 ? "" : "s"}`
    : n === 0 ? "no answer" : `first ${n}`;
  const items = shown.items.map((instant) => {
    const item = make("li", "", make("span", "instant", utc(instant)));
    if (local !== null) item.append(make("span", "local", local(instant)));
    if (other !== undefined && lacks(other, instant)) {
      item.append(make("span", "only", "only here"));
    }
    return item;
  });
  const parts = [make("h3", "", title), make("p", "count", count), make("ol", "", ...items)];
  if (shown.end !== null) {
    parts.push(make("p", complete(shown) ? "status" : "status fault", shown.end));
  }
  target.append(make("section", "list", ...parts));
}

function select(id: string, values: readonly (string | null)[], chosen: string): HTMLSelectElement {
  const made = element<HTMLSelectElement>(id);
  for (const value of values) made.add(new Option(value ?? "default of the format", value ?? ""));
  made.value = chosen;
  return made;
}

const input = (id: string): HTMLInputElement => element<HTMLInputElement>(id);
/** An empty field is an absent argument. */
const optional = (value: string): string | null => (value === "" ? null : value);

async function main(): Promise<void> {
  const response = await fetch("occura_wasm.wasm");
  if (!response.ok) throw new Error(`occura_wasm.wasm: ${response.status}`);
  const occura = await Occura.load(await response.arrayBuffer());
  const versions = occura.versions();
  element("versions").textContent = `Occura ${versions.engine}, tzdb ${versions.tzdb}`;

  for (const [policy, shown] of byPolicy(occura)) {
    show(element("policies"), policy, shown, CHANGE.zone);
  }
  for (const [format, shown] of byDialect(occura)) {
    show(element("dialects"), format, shown, null);
  }

  const format = select("format", Object.keys(versions.profiles), CHANGE.format);
  const text = element<HTMLTextAreaElement>("text");
  const [start, zone, from] = [input("start"), input("zone"), input("from")];
  const left = select("left", POLICIES, "pre-transition");
  const right = select("right", POLICIES, "pre-transition-elapsed");
  text.value = CHANGE.text;
  start.value = CHANGE.start ?? "";
  zone.value = CHANGE.zone ?? "";
  from.value = utc(CHANGE.from).replace("Z", "");
  // Only a help with typing, which older browsers lack.
  const zones = "supportedValuesOf" in Intl ? Intl.supportedValuesOf("timeZone") : [];
  element("zones").append(...zones.map((name) => new Option(name)));

  const update = (): void => {
    const results = element("results");
    results.replaceChildren();
    start.disabled = format.value !== "rrule-value";
    const milliseconds = Date.parse(`${from.value}Z`);
    if (Number.isNaN(milliseconds)) {
      results.append(make("p", "status fault", "“List from” is not a date and time in years 1 through 9999"));
      return;
    }
    const ask: Omit<Ask, "policy"> = {
      format: format.value,
      text: text.value,
      start: start.disabled ? null : optional(start.value),
      zone: optional(zone.value),
      from: BigInt(Math.ceil(milliseconds / 1000)),
    };
    const [a, b] = [left, right].map((policy) =>
      list(occura, { ...ask, policy: optional(policy.value) }, MOST)) as [List, List];
    show(results, left.selectedOptions[0]!.text, a, ask.zone, b);
    show(results, right.selectedOptions[0]!.text, b, ask.zone, a);
  };
  const form = element<HTMLFormElement>("form");
  let timer: number | undefined;
  form.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(update, PAUSE);
  });
  form.addEventListener("submit", (event) => event.preventDefault());
  update();
}

main().catch((error: unknown) => {
  element("versions").textContent = `The module did not load. ${String(error)}`;
});
