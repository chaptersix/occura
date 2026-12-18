import { RRuleTemporal } from "rrule-temporal";
import { Temporal } from "temporal-polyfill";
import { hrtime } from "node:process";

for (const name of ["UTC", "America/New_York"]) {
  const at = date => Temporal.ZonedDateTime.from(date + "T09:00[" + name + "]");
  const rule = new RRuleTemporal({
    rruleString: "FREQ=DAILY",
    dtstart: at("1990-01-01"),
  });
  const cursor = Temporal.Instant.from("2050-01-01T09:00Z").toZonedDateTimeISO(name);
  const expected = at(name === "UTC" ? "2050-01-02" : "2050-01-01");
  const samples = [];
  for (let i = 0; i < 102; i++) {
    const start = hrtime.bigint();
    const hit = rule.next(cursor, false);
    const elapsed = Number(hrtime.bigint() - start);
    if (expected.epochNanoseconds !== hit.epochNanoseconds) throw Error(String(hit));
    if (i) samples.push(elapsed);
  }
  samples.sort((a, b) => a - b);
  console.log(["rrule-temporal", name, ...[50, 95, 99, 100].map(i => samples[i])].join(","));
}
