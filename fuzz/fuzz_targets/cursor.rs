//! Cursor text and paging.
//!
//! A cursor carries a check over its text, so arbitrary bytes are almost all
//! rejected. This target takes a real cursor, replaces fields and computes the
//! check again. It also walks a window by saved cursors against `Plan::next`.
#![no_main]
use libfuzzer_sys::fuzz_target;
use occura::recurrence::*;

const WORK: usize = 20_000;
/// The documented maximum length of a cursor's text.
const LONGEST: usize = 256;
const PAGES: usize = 16;

/// The hand-built zone springs forward an hour here and falls back here.
const FORWARD: i64 = 1_741_485_600;
const BACK: i64 = 1_741_665_600;

/// Reads zero once the input is used up.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }
    fn below(&mut self, n: u8) -> u8 {
        self.next() % n
    }
    fn word(&mut self) -> u16 {
        u16::from_le_bytes([self.next(), self.next()])
    }
}

fn at(unix: i64) -> Instant {
    Instant::from_unix(unix).unwrap()
}

/// 128-bit FNV-1a, the check at the end of a cursor.
fn check(body: &str) -> u128 {
    body.bytes()
        .fold(0x6c62272e07bb014262b821756295c58d, |h, b| {
            (h ^ u128::from(b)).wrapping_mul(0x1000000000000000000013b)
        })
}

/// Any accepted text is short and is the cursor's own spelling.
fn parse(text: &str) -> Option<Cursor> {
    let cursor = text.parse::<Cursor>().ok()?;
    assert!(text.len() <= LONGEST);
    assert_eq!(cursor.to_string(), text);
    Some(cursor)
}

fn schedule(bytes: &mut Bytes, zoned: bool) -> String {
    let freq = [
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ][usize::from(bytes.below(7))];
    let interval = 1 + bytes.below(48);
    let mut rule = format!("FREQ={freq};INTERVAL={interval}");
    let count = bytes.next();
    if count != 0 {
        rule += &format!(";COUNT={}", u32::from(count) * 3);
    }
    let parts = bytes.next();
    for (bit, part) in [
        ";BYHOUR=1,2,3",
        ";BYMINUTE=0,30",
        ";BYSECOND=0,59",
        ";BYDAY=SU,TU",
        ";BYMONTHDAY=9,-1",
        ";BYMONTH=3,4",
        ";BYSETPOS=1,-1",
    ]
    .iter()
    .enumerate()
    {
        if parts & (1 << bit) != 0 {
            rule += part;
        }
    }
    let (day, hour, minute) = (7 + bytes.below(4), bytes.below(24), bytes.below(60));
    let (zone, z) = if zoned {
        (";TZID=Fuzz/Zone", "")
    } else {
        ("", "Z")
    };
    let date = |day: u8| format!("202503{day:02}T{hour:02}{minute:02}00{z}");
    let mut text = format!("DTSTART{zone}:{}\nRRULE:{rule}", date(day));
    let extra = bytes.next();
    if extra & 1 != 0 {
        text += &format!("\nRDATE{zone}:{}", date(day + 1 + extra / 2 % 3));
    }
    if extra & 128 != 0 {
        text += &format!("\nEXDATE{zone}:{}", date(day + extra / 8 % 3));
    }
    text
}

fn policy(bytes: &mut Bytes) -> Policy {
    Policy {
        gap: [
            Gap::Skip,
            Gap::ShiftForward,
            Gap::ShiftBackward,
            Gap::Transition,
            Gap::Error,
        ][usize::from(bytes.below(5))],
        overlap: [
            Overlap::Both,
            Overlap::Earlier,
            Overlap::Later,
            Overlap::Skip,
            Overlap::Error,
        ][usize::from(bytes.below(5))],
        sub_daily: [SubDaily::LocalLabels, SubDaily::Elapsed][usize::from(bytes.below(2))],
    }
}

/// Replace some fields of a real cursor and compute the check again.
fn forge(bytes: &mut Bytes, cursor: &Cursor) -> String {
    let text = cursor.to_string();
    let mut fields: Vec<String> = text.split('.').map(str::to_string).collect();
    fields.pop();
    for _ in 0..1 + bytes.below(3) {
        let i = 1 + usize::from(bytes.below(8));
        let old = u128::from_str_radix(&fields[i], 16).unwrap_or(0);
        fields[i] = match bytes.below(6) {
            0 => format!("{:x}", old.wrapping_add(u128::from(bytes.next()))),
            1 => format!("{:x}", old.saturating_sub(1 + u128::from(bytes.next()))),
            2 => format!("{:x}", old.wrapping_add(u128::from(bytes.word()) * 3600)),
            3 => format!(
                "{:x}",
                [0, 1, i64::MAX as u128, u64::MAX as u128, u128::MAX][usize::from(bytes.below(5))]
            ),
            4 => fields[1 + usize::from(bytes.below(8))].clone(),
            _ => format!("{:x}", bytes.word()),
        };
    }
    let body = fields.join(".");
    format!("{body}.{:x}", check(&body))
}

fuzz_target!(|data: &[u8]| {
    let mut bytes = Bytes(data);
    let zoned = bytes.next() % 2 == 1;
    let text = schedule(&mut bytes, zoned);
    let policy = policy(&mut bytes);
    // Start a day or so around the changes, and reach up to about six years.
    let start = FORWARD - 2 * 86_400 + i64::from(bytes.word()) * 5;
    let shift = u32::from(bytes.below(12));
    let length = i64::from(bytes.word()) << shift;
    let window = at(start)..at(start + length);
    let limits = Limits {
        work: WORK,
        items: 1 + usize::from(bytes.below(8)),
    };
    let choices = bytes.next();

    // Arbitrary text, as it is and with a correct check.
    let raw = String::from_utf8_lossy(bytes.0);
    parse(&raw);
    for body in [raw.to_string(), format!("occura1.{raw}")] {
        parse(&format!("{body}.{:x}", check(&body)));
    }

    let Ok(schedule) = Schedule::parse(&text) else {
        return;
    };
    let changes = [
        Transition {
            at: at(FORWARD),
            offset: 3600,
        },
        Transition {
            at: at(BACK),
            offset: 0,
        },
    ];
    let zone = Zone::new("Fuzz/Zone", "1", 0, &changes).unwrap();
    let plan = if zoned {
        schedule.compile_in(zone, policy)
    } else {
        schedule.compile()
    };
    let Ok(plan) = plan else {
        return;
    };

    let Ok(mut page) = plan.first_page(window.clone(), limits) else {
        return;
    };
    let mut items = Vec::new();
    let mut cursors = Vec::new();
    let mut complete = false;
    for _ in 0..PAGES {
        assert!(page.items.len() <= limits.items);
        assert!(page.items.iter().all(|t| window.contains(t)));
        items.append(&mut page.items);
        let Some(cursor) = page.more else {
            complete = true;
            break;
        };
        assert_eq!(items.last(), Some(&cursor.last()));
        let saved = cursor.to_string();
        let cursor = parse(&saved).expect("a produced cursor is accepted");
        let next = plan.next_page(window.clone(), &cursor, limits);
        let resumed = plan.resume(window.clone(), cursor.last(), limits);
        // The cursor never costs more than resuming by instant.
        match (&next, &resumed) {
            (Ok(a), Ok(b)) => {
                assert_eq!(
                    a.items,
                    b.items,
                    "{text:?} {policy:?} after {}",
                    cursor.last()
                );
                assert_eq!(a.more.is_some(), b.more.is_some());
            }
            (Err(e), Ok(_)) => panic!("{text:?} {policy:?}: next_page fails with {e:?}"),
            _ => {}
        }
        cursors.push(cursor);
        match next {
            Ok(p) => page = p,
            Err(_) => break,
        }
    }
    assert!(items.windows(2).all(|w| w[0] < w[1]), "{text:?} {policy:?}");

    // The pages against one successor at a time.
    let mut after = at(start - 1);
    let mut walked = 0;
    loop {
        if walked == items.len() && !complete {
            break;
        }
        match plan.next(after, WORK) {
            Ok(Next::At(hit)) if hit < window.end => {
                assert_eq!(items.get(walked), Some(&hit), "{text:?} {policy:?}");
                after = hit;
                walked += 1;
            }
            Ok(_) => {
                assert_eq!(walked, items.len(), "{text:?} {policy:?} after {after}");
                break;
            }
            Err(_) => break,
        }
    }

    // A forged cursor may skip or repeat, but must not panic or leave bounds.
    let Some(real) = cursors.get(usize::from(choices) % cursors.len().max(1)) else {
        return;
    };
    for _ in 0..4 {
        let Some(forged) = parse(&forge(&mut bytes, real)) else {
            continue;
        };
        if let Ok(page) = plan.next_page(window.clone(), &forged, limits) {
            assert!(page.items.len() <= limits.items);
            assert!(page
                .items
                .iter()
                .all(|t| window.contains(t) && *t > forged.last()));
            assert!(page.items.windows(2).all(|w| w[0] < w[1]));
        }
    }
});
