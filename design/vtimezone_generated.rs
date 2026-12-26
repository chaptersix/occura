//! Generated definitions, through the model and the evaluator.
//!
//! [`file`] draws a file from its parts, so that proptest can shrink it: one to four
//! observances of [`Drawn`], a definition that repeats the first or conflicts with it,
//! edits of single lines, and names. [`write`] turns it into text. Where a value has to
//! meet an onset, such as an UNTIL or an RDATE, it takes the onset from the labels of the
//! model. That only aims: both sides then read the text, and the answers are compared.
//!
//! The comparison is [`Definitions::zone`]. A difference is reported with the shrunk file
//! and decided by the profile. Do not change the generator to avoid it.
use super::sides::vtimezone_reference::{ical_reference as ical, Pattern};
use super::sides::{names, Definitions, Same};
use super::{kit, sides};
use proptest::prelude::*;
use proptest::sample::{select, Index};
use proptest::test_runner::{Config, RngSeed};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Mutex;

const SEED: u64 = 0x0172_2026_1225;
const CASES: u32 = 500;
/// The files of the fixed seed that are compared by default.
const SAMPLED: u32 = 100;

// ---------------------------------------------------------------- what is drawn

#[derive(Clone, Debug)]
struct Drawn {
    /// A clock reading, in seconds as if it were UTC.
    start: i64,
    /// Move the start to the first label of the rule.
    moved: bool,
    /// Places in the offsets of the file.
    from: Index,
    to: Index,
    rule: Option<(String, End)>,
    dates: Vec<Date>,
    daylight: bool,
}

#[derive(Clone, Debug)]
enum End {
    Never,
    Count(usize),
    /// So many seconds from the onset at this place, in UTC.
    Until(usize, i64),
}

/// A value of an RDATE.
#[derive(Clone, Debug)]
enum Date {
    /// So many seconds from the start.
    Near(i64),
    /// So many seconds from an onset of an observance, read with this one's TZOFFSETFROM.
    Onset(Index, usize, i64),
}

#[derive(Clone, Debug)]
enum Second {
    /// The same definition in another written form.
    Respelled(u8),
    /// The first definition with one difference.
    Changed(Index, Change),
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Start,
    From,
    To,
    Date,
    /// A part that repeats what DTSTART implies.
    Part,
    /// The observances in another order.
    Order,
    /// One observance less.
    Fewer,
}

/// A change of one line of a definition.
#[derive(Clone, Debug)]
enum Edit {
    Remove,
    Repeat,
    Value(&'static str),
    Parameter(&'static str),
    Before(&'static str),
}

#[derive(Clone, Debug)]
struct File {
    /// Few, so that observances share them.
    offsets: Vec<i64>,
    observances: Vec<Drawn>,
    then: Vec<Second>,
    edits: Vec<(Index, Edit)>,
    /// The TZID as TEXT and as it is asked for.
    name: (&'static str, &'static str),
    /// A second object that defines the name by its first observance alone.
    object: bool,
}

const DAY: i64 = 86_400;
const DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn label(text: &str) -> i64 {
    sides::instant(&format!("{text}Z"))
}

fn offsets() -> impl Strategy<Value = i64> {
    prop_oneof![
        8 => (-12..=14_i64).prop_map(|hours| hours * 3_600),
        2 => select(vec![20_700, -12_600, 34_200, 1_172, -17_762, 1, -1]),
        1 => select(vec![86_399, -86_399, 86_340, 0]),
    ]
}

/// The yearly rules of real definitions.
fn usual() -> impl Strategy<Value = String> {
    let day = prop_oneof![
        3 => select(vec!["BYDAY=1SU", "BYDAY=2SU", "BYDAY=-1SU", "BYDAY=4TH", "BYMONTHDAY=1"]),
        2 => select(vec!["BYDAY=SU;BYSETPOS=2", "BYDAY=SU;BYSETPOS=-1", "BYDAY=FR;BYMONTHDAY=23,24,25,26,27,28,29"]),
        1 => select(vec!["BYMONTHDAY=-1", "BYDAY=SU;BYMONTHDAY=8,9,10,11,12,13,14", "BYDAY=5FR"]),
    ];
    let month =
        prop_oneof![4 => select(vec!["3", "10", "11"]), 1 => select(vec!["1", "12", "2", "4,9"])];
    (month, day).prop_map(|(month, day)| format!("FREQ=YEARLY;BYMONTH={month};{day}"))
}

/// Rules with any part. Some of the combinations are refused.
fn any_rule() -> impl Strategy<Value = String> {
    fn list(
        name: &'static str,
        weight: u32,
        item: impl Strategy<Value = i64>,
    ) -> impl Strategy<Value = String> {
        let items = prop::collection::vec(item, 1..4);
        prop_oneof![
            10 - weight => Just(String::new()),
            weight => items.prop_map(move |items| {
                let items: Vec<String> = items.iter().map(i64::to_string).collect();
                format!(";{name}={}", items.join(","))
            }),
        ]
    }
    let signed =
        |most: i64| (1..=most, any::<bool>()).prop_map(|(n, back)| if back { -n } else { n });
    let weekday = (
        0..7_usize,
        prop_oneof![3 => Just(0), 1 => signed(5), 1 => signed(53)],
    );
    let weekday = weekday.prop_map(|(day, n)| match n {
        0 => DAYS[day].to_string(),
        n => format!("{n}{}", DAYS[day]),
    });
    let weekdays = prop_oneof![
        6 => Just(String::new()),
        4 => prop::collection::vec(weekday, 1..4).prop_map(|days| format!(";BYDAY={}", days.join(","))),
    ];
    let freq = prop_oneof![
        6 => Just("YEARLY"), 5 => Just("MONTHLY"), 4 => Just("WEEKLY"), 3 => Just("DAILY"),
        2 => Just("HOURLY"), 1 => Just("MINUTELY"), 1 => Just("SECONDLY"),
    ];
    let interval = prop_oneof![5 => Just(1_u32), 3 => 2..5_u32, 1 => select(vec![12, 400, 9_999])];
    let head = (freq, interval, prop::option::of(0..7_usize));
    // Weeks only in a rule that may have them, or most rules would be refused.
    let days = (
        list("BYMONTH", 3, 1..=12_i64),
        list("BYWEEKNO", 3, signed(53)),
        list("BYYEARDAY", 1, signed(366)),
        list("BYMONTHDAY", 3, signed(31)),
        weekdays,
    );
    let clocks = (
        list("BYHOUR", 1, 0..24_i64),
        list("BYMINUTE", 1, 0..60_i64),
        list("BYSECOND", 1, 0..60_i64),
        list("BYSETPOS", 4, signed(4)),
    );
    (head, days, clocks, 0..20_u8).prop_map(|((freq, interval, wkst), days, clocks, keep)| {
        let mut text = format!("FREQ={freq}");
        if interval > 1 {
            write!(text, ";INTERVAL={interval}").unwrap();
        }
        if let Some(day) = wkst {
            write!(text, ";WKST={}", DAYS[day]).unwrap();
        }
        // One in twenty keeps parts that its frequency cannot have.
        let (month, week, year_day, month_day, weekday) = days;
        let yearly = freq == "YEARLY" || keep == 0;
        text += &month;
        text += if yearly { &week } else { "" };
        text += if yearly { &year_day } else { "" };
        text += if freq != "WEEKLY" || keep == 0 {
            &month_day
        } else {
            ""
        };
        let plain = |days: &str| days.replace(|c: char| c.is_ascii_digit() || c == '-', "");
        text += &match freq {
            "MONTHLY" => weekday,
            "YEARLY" if week.is_empty() => weekday,
            _ if keep == 0 => weekday,
            _ => plain(&weekday),
        };
        let (hour, minute, second, position) = clocks;
        text += &(hour + &minute + &second);
        let positioned = text.contains(";BY");
        text + if positioned || keep == 0 {
            &position
        } else {
            ""
        }
    })
}

fn drawn() -> impl Strategy<Value = Drawn> {
    let start = prop_oneof![
        // Around the years of most files.
        10 => (label("19650101T000000")..label("20400101T000000")).prop_map(|t| t - t.rem_euclid(1_800)),
        2 => select(vec!["16010101T000000", "16010101T020000", "19700101T000000", "20070311T020000"]).prop_map(label),
        1 => (0..30 * DAY).prop_map(|t| ical::FIRST + t),
        1 => (0..400 * DAY).prop_map(|t| ical::LAST - t),
    ];
    let end = prop_oneof![
        1 => Just(End::Never),
        8 => (1..6_usize).prop_map(End::Count),
        16 => (0..5_usize, prop_oneof![3 => Just(0), 2 => select(vec![-1, 1]), 1 => -90_000..90_000_i64])
            .prop_map(|(place, by)| End::Until(place, by)),
    ];
    let rule = prop_oneof![2 => usual(), 3 => any_rule()];
    let near = prop_oneof![
        2 => (-900..900_i64).prop_map(|days| days * DAY),
        1 => select(vec![0, 1, -1, -3_600, -172_800, 172_800, 172_799]),
        1 => (-20_000..20_000_i64).prop_map(|hours| hours * 3_600),
    ];
    let date = prop_oneof![
        3 => near.prop_map(Date::Near),
        2 => (any::<Index>(), 0..4_usize, prop_oneof![4 => Just(0), 1 => select(vec![-1, 172_799, 172_800])])
            .prop_map(|(which, place, by)| Date::Onset(which, place, by)),
    ];
    let dates = prop_oneof![3 => Just(vec![]), 2 => prop::collection::vec(date, 1..4)];
    (
        start,
        prop::bool::weighted(0.6),
        any::<Index>(),
        any::<Index>(),
        prop::option::weighted(0.7, (rule, end)),
        dates,
        any::<bool>(),
    )
        .prop_map(|(start, moved, from, to, rule, dates, daylight)| Drawn {
            start,
            moved,
            from,
            to,
            rule,
            dates,
            daylight,
        })
}

/// Two yearly rules that go on, or end after some years, as in a real definition.
fn pair() -> impl Strategy<Value = Vec<Drawn>> {
    let start = select(vec![
        "16010101T020000",
        "19700101T000000",
        "20070101T020000",
    ]);
    let end = || prop_oneof![1 => Just(End::Never), 3 => (6..400_usize).prop_map(End::Count)];
    let days = || {
        select(vec![
            "BYDAY=2SU",
            "BYDAY=-1SU",
            "BYDAY=SU;BYSETPOS=1",
            "BYMONTHDAY=-1",
        ])
    };
    let one = |month: &'static str| {
        (start.clone(), days(), end(), any::<Index>(), any::<Index>()).prop_map(
            move |(start, day, end, from, to)| Drawn {
                start: label(start),
                moved: false,
                from,
                to,
                rule: Some((format!("FREQ=YEARLY;BYMONTH={month};{day}"), end)),
                dates: vec![],
                daylight: month == "3",
            },
        )
    };
    (one("3"), one("10")).prop_map(|(a, b)| vec![a, b])
}

fn edit() -> impl Strategy<Value = Edit> {
    let values = vec![
        "",
        "x",
        "+0100",
        "-0000",
        "+2400",
        "+010060",
        "+01",
        "0100",
        "+0160",
        "-235959",
        "20240310T020000Z",
        "20240310",
        "20240310T020060",
        "20240230T020000",
        "00000312T020000",
        "20240310t020000",
        "20240310T020000,20250309T020000",
        "20240310T020000,",
        "FREQ=YEARLY;UNTIL=20300101",
        "FREQ=YEARLY;UNTIL=20300101T000000",
        "FREQ=FORTNIGHTLY",
        "FREQ=YEARLY;COUNT=0",
        "FREQ=YEARLY;COUNT=2;UNTIL=20300101T000000Z",
        "FREQ=YEARLY;BYMONTH=13",
        "freq=yearly;count=2",
        "FREQ=YEARLY;UNTIL=19000101T000000Z",
        "FREQ=YEARLY;COUNT=2;COUNT=2",
        "FREQ=HOURLY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=DAILY",
        "BYDAY=SU",
        "FREQ=YEARLY;BYSETPOS=1",
    ];
    let parameters = vec![
        ";X-A=1",
        ";X-A",
        ";X-A=",
        ";TZID=Depot",
        ";TZID=",
        ";VALUE=DATE",
        ";VALUE=TEXT",
        ";VALUE=DATE-TIME",
        ";value=utc-offset",
        ";VALUE=RECUR",
        ";VALUE=PERIOD",
        ";X-A=\"a:b;c\"",
        ";X-A=\"a",
        ";TZID=Depot;VALUE=DATE",
        ";VALUE=DATE;VALUE=DATE",
        ";X-A=\u{1}",
    ];
    let lines = vec![
        "TZNAME:X",
        "COMMENT:x",
        "Room 4",
        "X_A:1",
        "EXDATE:20240310T020000",
        "EXRULE;X-A:x",
        "TZOFFSETTO:+0100",
        "TZOFFSETFROM:x",
        "DTSTART:20240101T000000",
        "TZID:Annex",
        "RRULE:FREQ=YEARLY;COUNT=1",
        "RDATE:20240310T020000",
        "RDATE;VALUE=PERIOD:20240310T020000/PT1H",
        "BEGIN:X-A\r\nTZID:Annex\r\nRoom 4\r\nEND:X-A",
        "TZURL:x\u{1}",
        "RDATE:2024\u{1}",
        "UID:x",
    ];
    prop_oneof![
        2 => Just(Edit::Remove),
        1 => Just(Edit::Repeat),
        5 => select(values).prop_map(Edit::Value),
        2 => select(parameters).prop_map(Edit::Parameter),
        3 => select(lines).prop_map(Edit::Before),
    ]
}

fn file() -> impl Strategy<Value = File> {
    let change = select(vec![
        Change::Start,
        Change::From,
        Change::To,
        Change::Date,
        Change::Part,
        Change::Order,
        Change::Fewer,
    ]);
    let second = prop_oneof![
        3 => any::<u8>().prop_map(Second::Respelled),
        1 => (any::<Index>(), change).prop_map(|(which, change)| Second::Changed(which, change)),
    ];
    let then = prop_oneof![7 => Just(vec![]), 3 => prop::collection::vec(second, 1..3)];
    let edits =
        prop_oneof![8 => Just(vec![]), 2 => prop::collection::vec((any::<Index>(), edit()), 1..3)];
    let name = prop_oneof![
        6 => Just(("Depot", "Depot")),
        2 => select(vec![
            ("/example.org/Depot", "/example.org/Depot"),
            ("Europe/Berlin", "Europe/Berlin"),
            ("Depot\\, North", "Depot, North"),
            ("Depot\\nNorth", "Depot\nNorth"),
            ("a\\\\b\\;c\\N", "a\\b;c\n"),
            ("Dépôt", "Dépôt"),
            (" Depot ", " Depot "),
            ("Depot\\x", "Depot\\x"),
        ]),
    ];
    let observances = prop_oneof![5 => prop::collection::vec(drawn(), 1..5), 1 => pair()];
    (
        prop::collection::vec(offsets(), 2..4),
        observances,
        then,
        edits,
        name,
        prop::bool::weighted(0.1),
    )
        .prop_map(|(offsets, observances, then, edits, name, object)| File {
            offsets,
            observances,
            then,
            edits,
            name,
            object,
        })
}

// ---------------------------------------------------------------- the text

/// A clock reading, kept inside the supported years.
fn reading(label: i64) -> String {
    let label = label.clamp(ical::FIRST, ical::LAST);
    let time = chrono::DateTime::from_timestamp(label, 0).unwrap();
    time.format("%Y%m%dT%H%M%S").to_string()
}

fn offset(offset: i64, seconds: bool) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let n = offset.abs();
    let text = format!("{sign}{:02}{:02}", n / 3_600, n / 60 % 60);
    match n % 60 {
        0 if !seconds => text,
        n => format!("{text}{n:02}"),
    }
}

/// An observance as its values.
#[derive(Clone, Debug)]
struct Written {
    daylight: bool,
    start: i64,
    from: i64,
    to: i64,
    rule: Option<String>,
    dates: Vec<i64>,
}

/// The first labels of a rule from a start, by the model. None if it is refused.
fn first_labels(rule: &str, start: i64) -> Vec<i64> {
    match ical::rule(rule, false) {
        // A period may have no label, so look at a few years only.
        Ok(recur) => Pattern::new(recur).labels(start, ical::LAST.min(start + 2_000 * DAY), 6),
        Err(_) => vec![],
    }
}

/// The observances with every value that is taken from an onset.
fn resolve(drawn: &[Drawn], offsets: &[i64]) -> Vec<Written> {
    let mut out: Vec<Written> = Vec::new();
    let mut onsets: Vec<Vec<i64>> = Vec::new();
    for o in drawn {
        let from = *o.from.get(offsets);
        // The sweep of a rule by the second over years is for the limits.
        let slow = |rule: &str| {
            ["HOURLY", "MINUTELY", "SECONDLY"]
                .iter()
                .any(|f| rule.contains(f))
        };
        let labels = match &o.rule {
            Some((rule, _)) if !slow(rule) => first_labels(rule, o.start),
            _ => vec![],
        };
        let start = match labels.first() {
            Some(&first) if o.moved => first,
            _ => o.start,
        };
        let labels: Vec<i64> = labels.into_iter().filter(|label| *label >= start).collect();
        let rule = o.rule.as_ref().map(|(rule, end)| match end {
            End::Never if !slow(rule) => rule.clone(),
            End::Never => format!("{rule};COUNT=2"),
            End::Count(count) => format!("{rule};COUNT={count}"),
            End::Until(place, by) => {
                let label = labels.get(*place).or(labels.last());
                let last = label.copied().unwrap_or(start + 3 * DAY) - from + by;
                format!("{rule};UNTIL={}Z", reading(last))
            }
        });
        let first = if rule.is_none() { vec![start] } else { labels };
        onsets.push(first.iter().map(|label| label - from).collect());
        out.push(Written {
            daylight: o.daylight,
            start,
            from,
            to: *o.to.get(offsets),
            rule,
            dates: vec![],
        });
    }
    for (o, written) in drawn.iter().zip(&mut out) {
        for date in &o.dates {
            let label = match date {
                Date::Near(by) => written.start + by,
                Date::Onset(which, place, by) => match which.get(&onsets) {
                    other if other.is_empty() => written.start,
                    other => other[place % other.len()] + written.from + by,
                },
            };
            written.dates.push(label);
        }
    }
    out
}

/// A list of values, of which the order and repeated ones do not count, and a number that
/// may have a zero or a sign in front.
fn respell(rule: &str) -> String {
    let part = |part: &str| {
        let Some((name, value)) = part.split_once('=') else {
            return part.to_string();
        };
        let mut items: Vec<String> = value.split(',').map(String::from).collect();
        if name.starts_with("BY") {
            if matches!(name, "BYMONTH" | "BYHOUR" | "BYMINUTE" | "BYSECOND") {
                for item in &mut items {
                    *item = format!("{item:0>2}");
                }
            }
            if name == "BYDAY" && items[0].starts_with(|c: char| c.is_ascii_digit()) {
                items[0].insert(0, '+');
            }
            items.reverse();
            items.push(items[0].clone());
        }
        format!("{name}={}", items.join(","))
    };
    let mut parts: Vec<String> = rule.split(';').map(part).collect();
    for (name, value) in [("INTERVAL=", "INTERVAL=1"), ("WKST=", "WKST=MO")] {
        if !rule.contains(name) {
            parts.push(value.into());
        }
    }
    parts.reverse();
    parts.join(";").to_lowercase()
}

/// The lines of an observance. `style` selects another written form, 0 the usual one.
fn observance(o: &Written, style: u8) -> Vec<String> {
    let has = |bit: u8| style & (1 << bit) != 0;
    let mut lines = vec![
        format!("DTSTART:{}", reading(o.start)),
        format!("TZOFFSETFROM:{}", offset(o.from, has(0))),
        format!("TZOFFSETTO:{}", offset(o.to, has(1))),
    ];
    lines.extend(o.rule.iter().map(|rule| match has(2) {
        true => format!("rrule:{}", respell(rule)),
        false => format!("RRULE:{rule}"),
    }));
    let dates: Vec<String> = o.dates.iter().map(|date| reading(*date)).collect();
    match has(3) {
        true if !dates.is_empty() => lines.push(format!("RDATE:{}", dates.join(","))),
        _ => lines.extend(dates.iter().map(|date| format!("RDATE:{date}"))),
    }
    if has(4) {
        lines.reverse();
    }
    if has(5) {
        lines.push("TZNAME:Summer".into());
        lines.extend(
            dates
                .first()
                .map(|date| format!("rdate;value=date-time:{date}")),
        );
    }
    if has(6) {
        for line in &mut lines {
            line.insert_str(4, "\r\n ");
        }
    }
    let name = match o.daylight != has(7) {
        true => "DAYLIGHT",
        false => "STANDARD",
    };
    lines.insert(0, format!("BEGIN:{name}"));
    lines.push(format!("END:{name}"));
    lines
}

fn definition(name: &str, observances: &[Written], style: u8) -> Vec<String> {
    let mut lines = vec!["BEGIN:VTIMEZONE".to_string(), format!("TZID:{name}")];
    lines.extend(observances.iter().flat_map(|o| observance(o, style)));
    lines.push("END:VTIMEZONE".into());
    lines
}

fn changed(observances: &[Written], which: &Index, change: Change) -> Vec<Written> {
    let mut out = observances.to_vec();
    let place = which.index(out.len());
    let o = &mut out[place];
    let less = |n: i64| if n > 0 { n - 1 } else { n + 1 };
    match change {
        Change::Start => o.start = less(o.start),
        Change::From => o.from = less(o.from),
        Change::To => o.to = less(o.to),
        Change::Date => match o.dates.pop() {
            Some(_) => {}
            None => o.dates.push(o.start),
        },
        Change::Part => {
            if let Some(rule) = &mut o.rule {
                let own = ["BYSECOND", "SECONDLY"]
                    .iter()
                    .any(|text| rule.contains(text));
                if !own {
                    write!(rule, ";BYSECOND={}", o.start.rem_euclid(60)).unwrap();
                }
            }
        }
        Change::Order => out.reverse(),
        Change::Fewer => drop(out.remove(place)),
    }
    out
}

fn apply(lines: &mut Vec<String>, place: &Index, edit: &Edit) {
    let inner: Vec<usize> = (0..lines.len())
        .filter(|&at| !lines[at].starts_with("BEGIN:") && !lines[at].starts_with("END:"))
        .collect();
    if inner.is_empty() {
        return;
    }
    let at = *place.get(&inner);
    let name = lines[at].find([':', ';']).unwrap_or(lines[at].len());
    match edit {
        Edit::Remove => drop(lines.remove(at)),
        Edit::Repeat => lines.insert(at, lines[at].clone()),
        Edit::Value(value) => {
            lines[at].truncate(name);
            write!(lines[at], ":{value}").unwrap();
        }
        Edit::Parameter(text) => lines[at].insert_str(name, text),
        Edit::Before(line) => lines.insert(at, line.to_string()),
    }
}

const EVENT: [&str; 4] = [
    "BEGIN:VEVENT",
    "UID:a",
    "DTSTART:20240101T000000Z",
    "END:VEVENT",
];

fn object(definitions: Vec<String>) -> Vec<String> {
    let mut lines = vec!["BEGIN:VCALENDAR".to_string(), "VERSION:2.0".into()];
    lines.extend(definitions);
    lines.extend(EVENT.map(String::from));
    lines.push("END:VCALENDAR".into());
    lines
}

fn write(file: &File) -> String {
    let observances = resolve(&file.observances, &file.offsets);
    let (name, _) = file.name;
    let mut lines = definition(name, &observances, 0);
    for second in &file.then {
        lines.extend(match second {
            Second::Respelled(style) => definition(name, &observances, *style),
            Second::Changed(which, change) => {
                definition(name, &changed(&observances, which, *change), 0)
            }
        });
    }
    for (place, edit) in &file.edits {
        apply(&mut lines, place, edit);
    }
    let mut lines = object(lines);
    if file.object {
        lines.extend(object(definition(name, &observances[..1], 0)));
    }
    lines.iter().map(|line| format!("{line}\r\n")).collect()
}

// ---------------------------------------------------------------- comparing

/// What the first row has for the name of the file.
fn check(text: &str, name: &str) -> String {
    let definitions = match Definitions::read(text.as_bytes()) {
        Ok(Ok(definitions)) => definitions,
        Ok(Err((fault, _))) => return format!("stream {fault}"),
        Err(difference) => panic!("{difference}\n{text}"),
    };
    let mut asked = names(text.as_bytes());
    asked.extend([name.to_string(), name.to_lowercase(), String::new()]);
    let mut first = None;
    for row in 0..definitions.rows().len() {
        for asked in &asked {
            let same = definitions.zone(row, asked);
            let same = same.unwrap_or_else(|difference| panic!("row {row}, {difference}\n{text}"));
            if row == 0 && asked == name {
                first = Some(match same {
                    Same::Nothing => "nothing".to_string(),
                    Same::Zone(zone) => match zone.changes.len() {
                        0 => "zone without a change".to_string(),
                        1..=9 => "zone with up to 9 changes".to_string(),
                        _ => "zone with more changes".to_string(),
                    },
                    Same::Fault((fault, _)) => fault,
                });
            }
        }
    }
    first.expect("the first row was asked for the name")
}

/// What the files of the fixed seed give. If a side, a limit or the generator changes, look
/// at what moved and why.
const FOUND: &[(&str, usize)] = &[
    ("InputLimit", 36),
    ("Invalid(ContentLine)", 5),
    ("Invalid(DateOrTime)", 2),
    ("Invalid(DateTimeSyntax)", 9),
    ("Invalid(DuplicateRulePart)", 1),
    ("Invalid(IcalConflict)", 68),
    ("Invalid(IcalObservance)", 14),
    ("Invalid(IcalOffset)", 27),
    ("Invalid(IcalOnset)", 1),
    ("Invalid(IcalRepeated)", 7),
    ("Invalid(MissingFrequency)", 1),
    ("Invalid(MissingStart)", 6),
    ("Invalid(OrdinalWeekday)", 1),
    ("Invalid(Parameter)", 1),
    ("Invalid(PositionAlone)", 3),
    ("Invalid(Property)", 1),
    ("Invalid(RulePart)", 1),
    ("Invalid(UntilType)", 1),
    ("Invalid(WeekNumberFrequency)", 2),
    ("Invalid(WeeklyMonthDay)", 1),
    ("Invalid(YearDayFrequency)", 1),
    ("Unsupported(LeapSecond)", 1),
    ("Unsupported(MultipleRules)", 1),
    ("Unsupported(TransitionSpacing)", 3),
    ("Unsupported(ValueType)", 11),
    ("nothing", 11),
    ("zone with more changes", 18),
    ("zone with up to 9 changes", 183),
    ("zone without a change", 83),
];

/// Compares the generated files and counts what the first row of each has.
fn compared(config: Config) -> BTreeMap<String, usize> {
    let found: Mutex<BTreeMap<String, usize>> = Mutex::default();
    // A saved failure would be replayed on top of the cases and counted. The failure prints
    // the shrunk file: add it to the written files or to a test here.
    let config = Config {
        failure_persistence: None,
        ..config
    };
    kit::on_every_core(config, file!(), file, |file| {
        let kind = check(&write(&file), file.name.1);
        *found.lock().unwrap().entry(kind).or_default() += 1;
    });
    found.into_inner().unwrap()
}

/// The first [`SAMPLED`] files of the fixed seed. `PROPTEST_CASES` and `PROPTEST_RNG_SEED`
/// don't change them: `every_generated_definition` in `vtimezone_compared.rs` takes both.
#[test]
fn generated_definitions_sample() {
    let found = compared(Config {
        cases: SAMPLED,
        rng_seed: RngSeed::Fixed(SEED),
        ..Config::default()
    });
    assert_eq!(found.values().sum::<usize>(), SAMPLED as usize);
}

/// All [`CASES`] files, and with the fixed seed their counts.
pub fn every_file() {
    let found = compared(kit::config(CASES, SEED));
    let ours = ["PROPTEST_CASES", "PROPTEST_RNG_SEED"].map(std::env::var_os);
    if ours == [None, None] {
        let found: Vec<(&str, usize)> = found.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        assert_eq!(found, FOUND);
    }
}

/// A definition of Depot with these observances, each as its lines joined by `|`.
fn depot(observances: &[String], more: &[String]) -> String {
    let mut lines = vec!["BEGIN:VTIMEZONE".to_string(), "TZID:Depot".into()];
    lines.extend_from_slice(more);
    for body in observances {
        lines.push("BEGIN:STANDARD".into());
        lines.extend(body.split('|').map(String::from));
        lines.push("END:STANDARD".into());
    }
    lines.push("END:VTIMEZONE".into());
    let lines = object(lines);
    lines.iter().map(|line| format!("{line}\r\n")).collect()
}

/// Definitions at a limit and one past it. The first number of each pair is the limit of
/// "Limits of a definition", and the arithmetic is that of "Periods of a definition".
#[test]
fn definitions_at_the_limits() {
    let from = |start: i64, rule: &str, until: i64| {
        let (start, until) = (reading(start), reading(until));
        format!(
            "DTSTART:{start}|TZOFFSETFROM:+0000|TZOFFSETTO:+0100|RDATE:{start}|RRULE:{rule};UNTIL={until}Z"
        )
    };
    // An observance with so many periods of so many seconds, without a label of its rule.
    let periods = |start: &str, freq: &str, length: i64, count: i64| {
        let start = label(start);
        let rule = format!("FREQ={freq};BYMONTH=2;BYMONTHDAY=30");
        from(start, &rule, start + (count - 1) * length)
    };
    // One with so many onsets, a day apart. The RDATE is one of them.
    let onsets = |start: &str, count: i64| {
        let start = label(start);
        from(start, "FREQ=DAILY", start + (count - 1) * DAY)
    };
    let twice = |start: &str, count: i64| {
        let start = label(start);
        let rule = "FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0,12;BYSETPOS=1";
        from(start, rule, start + (count - 1) * DAY)
    };
    let comments = |count: usize| vec!["COMMENT:x".to_string(); count];
    let plain = "DTSTART:20240101T000000|TZOFFSETFROM:+0000|TZOFFSETTO:+0100".to_string();
    let mut files: Vec<(String, [String; 2])> = Vec::new();
    let mut add = |name: &str, text: &dyn Fn(i64) -> String| {
        files.push((name.to_string(), [text(0), text(1)]));
    };
    for start in ["16010101T000000", "19700301T013000", "20240229T235959"] {
        for (freq, length) in [
            ("DAILY", DAY),
            ("HOURLY", 3_600),
            ("MINUTELY", 60),
            ("SECONDLY", 1),
        ] {
            let most = |more| periods(start, freq, length, 1_000_000 + more);
            add(&format!("{freq} from {start}"), &|more| {
                depot(&[most(more)], &[])
            });
        }
        add(&format!("two rules from {start}"), &|more| {
            let first = periods(start, "HOURLY", 3_600, 600_000);
            depot(&[first, periods(start, "DAILY", DAY, 400_000 + more)], &[])
        });
        add(&format!("weight from {start}"), &|more| {
            let midnight = format!("{}T000000", &start[..8]);
            depot(&[twice(&midnight, 500_000 + more)], &[])
        });
        add(&format!("onsets from {start}"), &|more| {
            depot(&[onsets(start, 65_536 + more)], &[])
        });
        add(&format!("onsets of two from {start}"), &|more| {
            depot(
                &[onsets(start, 65_535), onsets("20240101T000000", 1 + more)],
                &[],
            )
        });
    }
    // The days of the periods. A yearly rule from 1601 without an end has 9,999 − 1,601 + 1
    // = 8,399 periods of 366 days, and five have 15,370,170 days. So 629,830 are left. The
    // weighted periods stay below their limit: at the limit of the days they are at most
    // 5 × 8,399 + 629,830 = 671,825, and one past it at most 671,826.
    let days = |last: &[String]| {
        let yearly = "DTSTART:16010101T000000|TZOFFSETFROM:+0000|TZOFFSETTO:+0100|RDATE:16010101T000000|RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30";
        let mut all = vec![yearly.to_string(); 5];
        all.extend_from_slice(last);
        depot(&all, &[])
    };
    let first = "16010101T000000";
    for (freq, length) in [
        ("DAILY", DAY),
        ("HOURLY", 3_600),
        ("MINUTELY", 60),
        ("SECONDLY", 1),
    ] {
        add(&format!("days of a {freq} rule"), &|more| {
            days(&[periods(first, freq, length, 629_830 + more)])
        });
    }
    // 20,317 months of 31 days, through January 3294, have 629,827 days, and 3 days are left.
    add("days of a MONTHLY rule", &|more| {
        let rule = "FREQ=MONTHLY;BYMONTH=2;BYMONTHDAY=30";
        let monthly = from(label(first), rule, label("32940101T000000"));
        days(&[monthly, periods(first, "DAILY", DAY, 3 + more)])
    });
    // 89,975 weeks from a Monday have 629,825 days, and 5 days are left. No week has a
    // second Monday.
    add("days of a WEEKLY rule", &|more| {
        let rule = "FREQ=WEEKLY;BYDAY=MO;BYSETPOS=2";
        let start = label(first);
        let weekly = from(start, rule, start + 89_974 * 7 * DAY);
        days(&[weekly, periods(first, "DAILY", DAY, 5 + more)])
    });
    add("observances", &|more| {
        depot(&vec![plain.clone(); 1_024 + more as usize], &[])
    });
    add("properties of the definition", &|more| {
        depot(
            std::slice::from_ref(&plain),
            &comments(4_095 + more as usize),
        )
    });
    add("properties of an observance", &|more| {
        let lines = comments(4_093 + more as usize).join("|");
        depot(&[format!("{plain}|{lines}")], &[])
    });
    let found = super::on_every_core(&files, |(name, texts)| {
        let kinds = texts.each_ref().map(|text| check(text, "Depot"));
        (name.clone(), kinds)
    });
    assert_eq!(found.len(), 33);
    for (name, [at, past]) in found {
        assert!(at.starts_with("zone"), "{name}: {at}");
        assert_eq!(past, "InputLimit", "{name}");
    }
}
