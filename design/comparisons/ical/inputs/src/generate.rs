//! Series from fixed seeds, inside the scope of "Overrides" in
//! `docs/rfc5545.md`: IANA names and instants from 2000 through 2025.

use crate::{Input, json};
use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta, Weekday};

/// SplitMix64, so that the inputs depend on no crate.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % n
    }

    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        low + self.below((high - low + 1) as u64) as i64
    }

    pub fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize]
    }
}

/// A zone and its offsets from UTC in hours, in January and in June.
#[derive(Clone, Copy, PartialEq)]
struct Zone(&'static str, i64, i64);

const UTC: Zone = Zone("UTC", 0, 0);
const NEW_YORK: Zone = Zone("America/New_York", -5, -4);
const BERLIN: Zone = Zone("Europe/Berlin", 1, 2);
const TOKYO: Zone = Zone("Asia/Tokyo", 9, 9);

/// A daily or weekly series with COUNT.
struct Plan {
    zone: Zone,
    /// The values are dates.
    date: bool,
    start: NaiveDateTime,
    step: i64,
    count: i64,
    weekly: bool,
    interval: i64,
    /// Length in seconds, or in days for dates.
    length: i64,
    duration: bool,
}

impl Plan {
    /// The reading of instance `i`, from 0.
    fn at(&self, i: i64) -> NaiveDateTime {
        self.start + TimeDelta::days(self.step * i)
    }

    /// A property with a reading in the basis of the series.
    fn line(&self, name: &str, at: NaiveDateTime) -> String {
        if self.date {
            format!("{name};VALUE=DATE:{}", at.format("%Y%m%d"))
        } else if self.zone == UTC {
            format!("{name}:{}", at.format("%Y%m%dT%H%M%SZ"))
        } else {
            format!("{name};TZID={}:{}", self.zone.0, at.format("%Y%m%dT%H%M%S"))
        }
    }

    fn length_line(&self, name: &str, start: NaiveDateTime, length: i64, duration: bool) -> String {
        match (duration, self.date) {
            (true, true) => format!("DURATION:P{length}D"),
            (true, false) => format!("DURATION:PT{}M", length / 60),
            (false, true) => self.line(name, start + TimeDelta::days(length)),
            (false, false) => self.line(name, start + TimeDelta::seconds(length)),
        }
    }

    fn master(&self, extra: &[String]) -> String {
        let mut lines = vec![
            self.line("DTSTART", self.start),
            self.length_line("DTEND", self.start, self.length, self.duration),
        ];
        let frequency = if self.weekly { "WEEKLY" } else { "DAILY" };
        let interval = match self.interval {
            1 => String::new(),
            n => format!(";INTERVAL={n}"),
        };
        lines.push(format!(
            "RRULE:FREQ={frequency}{interval};COUNT={}",
            self.count
        ));
        lines.extend_from_slice(extra);
        lines.join("\n")
    }

    /// An override with DTSTART and an end, `shift` from its key.
    fn moved(
        &self,
        key: NaiveDateTime,
        range: bool,
        shift: TimeDelta,
        length: i64,
        duration: bool,
    ) -> String {
        let name = if range {
            "RECURRENCE-ID;RANGE=THISANDFUTURE"
        } else {
            "RECURRENCE-ID"
        };
        let start = key + shift;
        [
            self.line(name, key),
            self.line("DTSTART", start),
            self.length_line("DTEND", start, length, duration),
        ]
        .join("\n")
    }

    fn shift(&self, random: &mut Random) -> TimeDelta {
        if self.date {
            return TimeDelta::days(random.of(&[-2, -1, 1, 2]));
        }
        TimeDelta::minutes(random.of(&[-180, -60, -30, 30, 60, 120, 1440, -1440, 2880]))
    }
}

/// A series that starts on `day`.
fn plan(random: &mut Random, zone: Zone, day: NaiveDate) -> Plan {
    let weekly = random.below(4) == 0;
    let interval = if random.below(4) == 0 {
        random.between(2, 3)
    } else {
        1
    };
    let hour = random.between(8, 18) as u32;
    let minute = random.of(&[0, 15, 30]);
    Plan {
        zone,
        date: false,
        start: day.and_hms_opt(hour, minute, 0).unwrap(),
        step: interval * if weekly { 7 } else { 1 },
        count: random.between(4, 8),
        weekly,
        interval,
        length: random.of(&[1800, 2700, 3600, 5400, 7200]),
        duration: random.below(2) == 0,
    }
}

fn date_plan(random: &mut Random, day: NaiveDate) -> Plan {
    let mut plan = plan(random, UTC, day);
    plan.date = true;
    plan.start = day.into();
    plan.length = random.between(1, 2);
    plan
}

/// A day in June, when no zone used here changes its offset.
fn june(random: &mut Random) -> NaiveDate {
    let year = random.between(2000, 2025) as i32;
    NaiveDate::from_ymd_opt(year, 6, random.between(1, 10) as u32).unwrap()
}

/// The zone, the day and whether it is a spring change.
fn change(random: &mut Random) -> (Zone, NaiveDate, bool) {
    let zone = random.of(&[NEW_YORK, BERLIN]);
    let year = random.between(2008, 2025) as i32;
    let spring = random.below(2) == 0;
    let sunday =
        |month, nth| NaiveDate::from_weekday_of_month_opt(year, month, Weekday::Sun, nth).unwrap();
    let last_sunday = |month| {
        let end = NaiveDate::from_ymd_opt(year, month, 31).unwrap();
        end - TimeDelta::days(i64::from(end.weekday().num_days_from_sunday()))
    };
    let day = match (zone == NEW_YORK, spring) {
        (true, true) => sunday(3, 2),
        (true, false) => sunday(11, 1),
        (false, true) => last_sunday(3),
        (false, false) => last_sunday(10),
    };
    (zone, day, spring)
}

fn input(
    set: &str,
    kind: &str,
    number: usize,
    plan: &Plan,
    master: Option<(String, bool, u32)>,
    overrides: Vec<String>,
    window: (NaiveDateTime, NaiveDateTime),
) -> Input {
    let zone = if plan.date { "UTC" } else { plan.zone.0 };
    let head = format!(
        "\"case\":\"{set}-{kind}-{number:03}\",\"zone\":\"{zone}\",\"master\":{},\"overrides\":{}",
        json::component(master.as_ref()),
        json::strings(&overrides)
    );
    Input {
        head,
        master,
        overrides,
        window,
        expressible: true,
    }
}

/// From ten days before the start to ten days after the last instance.
fn whole(plan: &Plan) -> (NaiveDateTime, NaiveDateTime) {
    let margin = TimeDelta::days(10);
    (plan.start - margin, plan.at(plan.count - 1) + margin)
}

/// Series in June: one to three single overrides that move an instance or
/// change its length, or one range.
pub fn ordinary() -> Vec<Input> {
    let mut random = Random(0x0C_CA_06_01);
    let mut out = Vec::new();
    for number in 0..200 {
        let day = june(&mut random);
        let plan = if number % 10 == 9 {
            date_plan(&mut random, day)
        } else {
            let zone = random.of(&[UTC, NEW_YORK, BERLIN, TOKYO]);
            plan(&mut random, zone, day)
        };
        let range = number % 4 == 3;
        let overrides = if range {
            let key = plan.at(random.between(1, plan.count - 2));
            let shift = plan.shift(&mut random);
            vec![plan.moved(key, true, shift, plan.length, plan.duration)]
        } else {
            let first = random.between(0, plan.count - 1);
            (0..random.between(1, 3))
                .map(|i| {
                    let key = plan.at((first + i) % plan.count);
                    let shift = plan.shift(&mut random);
                    let length = plan.length * random.between(1, 2);
                    let duration = random.below(2) == 0;
                    plan.moved(key, false, shift, length, duration)
                })
                .collect()
        };
        let kind = if range { "range" } else { "single" };
        let master = Some((plan.master(&[]), false, 0));
        out.push(input(
            "generated",
            kind,
            number,
            &plan,
            master,
            overrides,
            whole(&plan),
        ));
    }
    out
}

const KINDS: [&str; 18] = [
    "range-across-change",
    "single-across-change",
    "two-ranges",
    "single-after-range",
    "cancelled-override",
    "cancelled-range",
    "cancelled-master",
    "unmatched-key",
    "exdate-on-override",
    "rdate-exdate-under-range",
    "one-key-twice",
    "utc-key-on-zoned",
    "no-end",
    "no-dtstart",
    "moved-into-window",
    "moved-out-of-window",
    "no-master",
    "date-range",
];

fn exclusion(kind: &str, number: usize, random: &mut Random) -> Input {
    let plan = if kind.ends_with("across-change") {
        let (zone, day, spring) = change(random);
        let mut plan = plan(random, zone, day - TimeDelta::days(2));
        (plan.weekly, plan.interval, plan.step) = (false, 1, 1);
        // Half of them start inside the hour that the change skips or repeats.
        if random.below(2) == 0 {
            let hour = if zone == NEW_YORK && !spring { 1 } else { 2 };
            plan.start = plan.start.date().and_hms_opt(hour, 30, 0).unwrap();
        }
        plan
    } else if kind == "date-range" {
        let day = june(random);
        date_plan(random, day)
    } else {
        let zone = random.of(&[NEW_YORK, BERLIN, UTC]);
        let zone = if kind == "utc-key-on-zoned" && zone == UTC {
            NEW_YORK
        } else {
            zone
        };
        let day = june(random);
        plan(random, zone, day)
    };
    let k = random.between(1, plan.count - 3);
    let key = plan.at(k);
    let shift = plan.shift(random);
    let longer = plan.length * 2;
    let single = |key| plan.moved(key, false, shift, longer, false);
    let range = |key| plan.moved(key, true, shift, longer, false);
    let cancel = |name: &str| format!("{}\nSTATUS:CANCELLED", plan.line(name, key));
    let mut extra = Vec::new();
    let mut window = whole(&plan);
    let overrides = match kind {
        "range-across-change" | "date-range" => vec![range(key)],
        "single-across-change" => {
            vec![plan.moved(
                key,
                false,
                TimeDelta::days(1),
                plan.length,
                random.below(2) == 0,
            )]
        }
        "two-ranges" => {
            let later = plan.at(k + 2);
            vec![
                range(key),
                plan.moved(later, true, shift * 2, plan.length, false),
            ]
        }
        "single-after-range" => vec![
            range(key),
            plan.moved(plan.at(k + 1), false, -shift, plan.length, false),
        ],
        "cancelled-override" => vec![cancel("RECURRENCE-ID")],
        "cancelled-range" => vec![cancel("RECURRENCE-ID;RANGE=THISANDFUTURE")],
        "cancelled-master" => vec![single(key)],
        "unmatched-key" => {
            let stray = key + TimeDelta::minutes(7);
            vec![plan.moved(stray, random.below(2) == 0, shift, plan.length, false)]
        }
        "exdate-on-override" => {
            extra.push(plan.line("EXDATE", key));
            vec![single(key)]
        }
        "rdate-exdate-under-range" => {
            extra.push(plan.line("RDATE", plan.at(k + 1) + TimeDelta::hours(5)));
            extra.push(plan.line("EXDATE", plan.at(k + 2)));
            vec![range(key)]
        }
        "one-key-twice" => {
            let one = format!("{}\nSEQUENCE:2", single(key));
            let other = format!(
                "{}\nSEQUENCE:1",
                plan.moved(key, false, -shift, plan.length, false)
            );
            if random.below(2) == 0 {
                vec![one, other]
            } else {
                vec![other, one]
            }
        }
        "utc-key-on-zoned" => {
            let at = key - TimeDelta::hours(plan.zone.2);
            let moved = single(key);
            let (_, rest) = moved.split_once('\n').unwrap();
            vec![format!(
                "RECURRENCE-ID:{}\n{rest}",
                at.format("%Y%m%dT%H%M%SZ")
            )]
        }
        "no-end" => vec![
            [
                plan.line("RECURRENCE-ID", key),
                plan.line("DTSTART", key + shift),
            ]
            .join("\n"),
        ],
        "no-dtstart" => vec![[plan.line("RECURRENCE-ID", key), "SUMMARY:moved".into()].join("\n")],
        "moved-into-window" | "moved-out-of-window" => {
            let far = plan.moved(key, false, TimeDelta::days(100), plan.length, false);
            let at = if kind == "moved-into-window" {
                key + TimeDelta::days(100)
            } else {
                key
            };
            // The instant by the June offset, so that no instance of another
            // day reaches the window or ends on its edge.
            let at = at - TimeDelta::hours(plan.zone.2);
            window = (at - TimeDelta::hours(12), at + TimeDelta::hours(12));
            vec![far]
        }
        "no-master" => vec![single(key), single(plan.at(k + 1))],
        _ => unreachable!("{kind}"),
    };
    let master =
        (kind != "no-master").then(|| (plan.master(&extra), kind == "cancelled-master", 0));
    input("irregular", kind, number, &plan, master, overrides, window)
}

/// Twenty series of each kind that the plan excludes or that the profile
/// decides by a Choice.
pub fn irregular() -> Vec<Input> {
    let mut random = Random(0x0C_CA_06_02);
    let mut out = Vec::new();
    for kind in KINDS {
        for number in 0..20 {
            out.push(exclusion(kind, number, &mut random));
        }
    }
    out
}
