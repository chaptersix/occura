// Times calls through the wrapper: mise run wasm-bench. Use an idle machine.
import { readFileSync } from "node:fs";
import { cpus } from "node:os";
import { Occura } from "../target/js/occura.js";

const wasm = "../target/wasm32-unknown-unknown/release/occura_wasm.wasm";
const occura = await Occura.load(readFileSync(new URL(wasm, import.meta.url)));

/** Nanoseconds per call: the median and range of 21 samples of about 20 ms. */
function time(name, calls, run) {
  const sample = (repeats) => {
    const start = process.hrtime.bigint();
    for (let i = 0; i < repeats; i++) run(i);
    return Number(process.hrtime.bigint() - start);
  };
  // Warm up for long enough that V8 has optimized both sides.
  let repeats = 1;
  while (sample(repeats) < 20e6) repeats *= 2;
  sample(repeats * 5);
  const all = Array.from({ length: 21 }, () => sample(repeats) / repeats / calls);
  all.sort((a, b) => a - b);
  const [low, middle, high] = [0, 10, 20].map((i) => all[i].toFixed(0));
  console.log(`${name},${calls},${middle},${low},${high}`);
}

const now = 1_800_000_000n;
const zone = "America/New_York";
const shapes = {
  "UTC daily RRULE": ["rrule-value", "FREQ=DAILY", { start: "20250101T090000Z" }],
  "New York daily RRULE": ["rrule-value", "FREQ=DAILY", { start: "20250101T090000", zone }],
  "New York weekday cron": ["cron-kubernetes", "30 9 * * 1-5", { zone }],
};

console.log(`# Node ${process.version}, V8 ${process.versions.v8}, ${cpus()[0].model}`);
console.log("operation,calls,median ns per call,least,most");
for (const [name, [format, text, options]] of Object.entries(shapes)) {
  const schedule = occura.open(format, text, options);
  time(`${name}: next`, 1, (i) => schedule.next(now + BigInt(i % 1000) * 3600n));
  time(`${name}: matches`, 1, () => schedule.matches(now));
  time(`${name}: between with 8 items`, 1, () => schedule.between(now, now + 86_400n * 30n, 8));
  time(`${name}: open and close`, 1, () => occura.open(format, text, options).close());
  schedule.close();
}

// 10,000 rows, all different: a third of each shape above.
const rows = 10_000;
const pick = (i) => Object.values(shapes)[i % 3];
const pad = (n) => String(n).padStart(2, "0");
const clock = (i) => `${pad(Math.floor(i / 3600) % 24)}${pad(Math.floor(i / 60) % 60)}${pad(i % 60)}`;
const columns = {
  format: Array.from({ length: rows }, (_, i) => pick(i)[0]),
  text: Array.from({ length: rows }, (_, i) =>
    i % 3 === 2 ? `${i % 60} ${Math.floor(i / 60) % 24} * * ${i % 7}` : pick(i)[1]),
  start: Array.from({ length: rows }, (_, i) =>
    [`20250101T${clock(i)}Z`, `20250101T${clock(i)}`, null][i % 3]),
  zone: Array.from({ length: rows }, (_, i) => pick(i)[2].zone ?? null),
};
const batch = occura.openBatch(columns);
const failed = batch.next(now).status.filter((status) => status !== 0).length;
if (failed > 0) throw new Error(`${failed} rows failed`);
time("batch next, kept", rows, () => batch.next(now));
time("batch due in a day, kept", rows, () => batch.due(now, now + 86_400n, 2));
batch.close();
const text = occura.openBatch(columns, false);
time("batch next, opened again", rows, () => text.next(now));
text.close();
time("batch open and close", rows, () => occura.openBatch(columns).close());
const single = columns.text.map((_, i) => occura.open(columns.format[i], columns.text[i], {
  start: columns.start[i], zone: columns.zone[i],
}));
time("the same rows one by one: next", rows, () => {
  for (const schedule of single) schedule.next(now);
});
