//! Replay core proofs and check their dependency closure with a second kernel.
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    io::{BufRead, BufReader},
    path::Path,
    process::Command,
};

use occura::recurrence::{Gap, Overlap};
#[path = "../src/recurrence/civil_oracle.rs"]
mod civil_oracle;

fn lean_policy(gap: Gap, overlap: Overlap) -> (&'static str, &'static str) {
    let gap = match gap {
        Gap::Skip => "skip",
        Gap::ShiftForward => "forward",
        Gap::ShiftBackward => "backward",
        Gap::Transition => "boundary",
        Gap::Error => "reject",
    };
    let overlap = match overlap {
        Overlap::Skip => "skip",
        Overlap::Earlier => "earlier",
        Overlap::Later => "later",
        Overlap::Both => "both",
        Overlap::Error => "reject",
    };
    (gap, overlap)
}

fn ranked_certificate() -> String {
    use occura::recurrence::{Error, Instant, Limits, Page, Schedule};
    use std::fmt::Write;
    let mut proof = String::from(
        "import RankedWindow\nnamespace Occura.RankedCertificate\nopen RankedWindow\n",
    );
    let origin = "00010101T000000Z"
        .parse::<Instant>()
        .unwrap()
        .unix_seconds();
    let tick = |n: i64| Instant::from_unix(origin + n).unwrap();
    let index = |t: Instant| t.unix_seconds() - origin;
    let observe = |reply: Result<Page, Error>| match reply {
        Err(Error::BudgetExceeded) => ".budget".to_owned(),
        Ok(page) => {
            let hits = page.items.into_iter().map(index).collect::<Vec<_>>();
            let more = page
                .more
                .map_or_else(|| "none".to_owned(), |t| format!("some {}", index(t)));
            format!(".success ({hits:?},{more})")
        }
        Err(e) => panic!("unexpected ranked reply {e:?}"),
    };
    for (case, (seed, last, add, hi)) in [
        (0, 0, 1, 2),
        (1, 2_147_483_649, 2_147_483_650, 2_147_483_651),
        (0, 315_537_897_597, 315_537_897_598, 315_537_897_599),
        (
            63_082_281_600,
            63_082_281_601,
            63_082_368_000,
            63_082_454_400,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "DTSTART:{}\nRRULE:FREQ=SECONDLY;UNTIL={}\nRDATE:{}",
            tick(seed),
            tick(last),
            tick(add)
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let window = tick(last)..tick(hi);
        for size in [1, 2, 65536] {
            let first = plan
                .between(window.clone(), Limits { items: 1, work: 2 })
                .unwrap();
            let cursor = first.more.expect("expected a continuation");
            let short = plan.resume(window.clone(), cursor, Limits { items: 1, work: 0 });
            let paid = plan.resume(
                window.clone(),
                cursor,
                Limits {
                    items: size,
                    work: 1,
                },
            );
            let replies = [observe(Ok(first)), observe(short), observe(paid)].join(", ");
            writeln!(proof,
                "theorem retry_{case}_{size} : suffixTrace {seed} {last} {add} {hi} {size} = [{replies}] := by
  apply suffix_retry <;> decide").unwrap();
        }
    }
    proof.push_str("end Occura.RankedCertificate\n");
    proof
}

fn explicit_certificate() -> String {
    use occura::recurrence::{
        Error, Instant, Next, Policy, Schedule, Transition, Zone, PRE_TRANSITION,
    };
    use std::fmt::Write;
    let mut proof = String::from(
        "import ExplicitReplay\nnamespace Occura.ExplicitCertificate\nopen ExplicitReplay\n",
    );
    let origin = "00010101T000000Z"
        .parse::<Instant>()
        .unwrap()
        .unix_seconds();
    let tick = |n: i64| Instant::from_unix(origin + n).unwrap();
    let changes = [
        Transition {
            at: tick(86400),
            offset: 1800,
        },
        Transition {
            at: tick(345600),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "fixture", 0, &changes).unwrap();
    for a in [false, true] {
        for b in [false, true] {
            let mut text = String::from("DTSTART;TZID=Test:00010102T001500\nRDATE;TZID=Test:00010105T001500,00010105T001500");
            if a {
                text.push_str("\nEXDATE;TZID=Test:00010102T001500");
            }
            if b {
                text.push_str("\nEXDATE;TZID=Test:00010105T001500");
            }
            let schedule = Schedule::parse(&text).unwrap();
            for i in 0..5 {
                for j in 0..5 {
                    let gap = civil_oracle::policies(i).0;
                    let overlap = civil_oracle::policies(j).1;
                    let (g, f) = lean_policy(gap, overlap);
                    let mut check = "apply replay\n  with_unfolding_all rfl".to_owned();
                    let observed = match schedule.compile_in(
                        zone.clone(),
                        Policy {
                            gap,
                            overlap,
                            ..PRE_TRANSITION
                        },
                    ) {
                        Err(Error::MissingTime) => ".error (.projection .missing)".to_owned(),
                        Err(Error::RepeatedTime) => ".error (.projection .repeated)".to_owned(),
                        Err(e) => panic!("{text} {gap:?} {overlap:?}: {e:?}"),
                        Ok(plan) => {
                            let page = plan
                                .between(tick(0)..tick(432000), Default::default())
                                .unwrap();
                            assert!(page.more.is_none());
                            let xs: Vec<_> = page
                                .items
                                .iter()
                                .map(|t| t.unix_seconds() - origin)
                                .collect();
                            check = format!("apply witness _ _ _ _ {xs:?}\n  · with_unfolding_all rfl\n  · decide\n  · with_unfolding_all exact ⟨rfl,rfl⟩\n  · with_unfolding_all rfl");
                            let mut trace = Vec::new();
                            for t in [85499, 85500, 86400, 87300, 344700, 346500].map(tick) {
                                for work in [0, 1] {
                                    let answer = match plan.next(t, work) {
                                        Ok(Next::KnownEmpty) => ".knownEmpty".to_owned(),
                                        Ok(Next::Exhausted) => ".exhausted".to_owned(),
                                        Ok(Next::At(x)) => {
                                            format!(".atTick ({})", x.unix_seconds() - origin)
                                        }
                                        Err(Error::BudgetExceeded) => ".budget".to_owned(),
                                        Err(e) => panic!("next: {e:?}"),
                                    };
                                    let hit = match plan.matches(t, work) {
                                        Ok(true) => "some true",
                                        Ok(false) => "some false",
                                        Err(Error::BudgetExceeded) => "none",
                                        Err(e) => panic!("matches: {e:?}"),
                                    };
                                    trace.push(format!("({answer},{hit})"));
                                }
                            }
                            format!(".ok [{}]", trace.join(","))
                        }
                    };
                    writeln!(
                        proof,
                        "theorem explicit_{i}_{j}_{a}_{b} :
    validTrace (fixture .{g} .{f} {a} {b}) ({observed}) := by
  {check}"
                    )
                    .unwrap();
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem explicit_").count(), 100);
    proof.push_str("end Occura.ExplicitCertificate\n");
    proof
}

// Translate only the finite result alphabet. All decisions come from the
// same Rust functions called by the Kani harness, with work capped at two.
fn civil_certificate() -> String {
    use civil_oracle::{decision, policies, Decision};
    use std::fmt::Write;
    let mut proof = String::from(
        "import BudgetQuery\nnamespace Occura.CivilCertificate\nopen BudgetQuery Work\n",
    );
    for mode in 0..=4 {
        let (gap, overlap) = policies(mode);
        let (gap, overlap) = lean_policy(gap, overlap);
        writeln!(
            proof,
            "theorem mode_{mode} : civilMode {mode} = (.{gap}, .{overlap}) := by rfl"
        )
        .unwrap();
        for fold in [false, true] {
            for included in [false, true] {
                for boundary in [false, true] {
                    for work in 0..=2 {
                        let expected = match decision(fold, included, mode, work, boundary) {
                            Decision::Budget => ".budget",
                            Decision::Missing => ".failure .missing",
                            Decision::Repeated => ".failure .repeated",
                            Decision::Candidate => ".done [x]",
                            Decision::Addition => ".done [t + width]",
                        };
                        let relation = if boundary { "=" } else { "≠" };
                        let budget = if work == 2 {
                            "2 ≤ w".to_string()
                        } else {
                            format!("w = {work}")
                        };
                        writeln!(proof,
                            "theorem case_{mode}_{fold}_{included}_{boundary}_{work} (t width x : Int) (w : Nat)
    (_label : x {relation} t) (_budget : {budget}) :
    civilOracle {fold} {included} {mode} w t width x = {expected} := by
  unfold civilOracle
  grind").unwrap();
                    }
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem case_").count(), 120);
    assert_eq!(proof.matches("theorem mode_").count(), 5);
    proof.push_str("end Occura.CivilCertificate\n");
    proof
}

#[path = "../src/recurrence/filtered_oracle.rs"]
mod filtered_oracle;

// Every coordinate is a civil second from 0001-01-01. Construct local
// labels separately from the observed UTC results.
fn collision_certificate() -> String {
    use occura::recurrence::{Error, Instant, Limits, Schedule, Transition, Zone, PRE_TRANSITION};
    use std::fmt::Write;
    let origin = "00010101T000000Z"
        .parse::<Instant>()
        .unwrap()
        .unix_seconds();
    let tick = |n: i64| Instant::from_unix(origin + n).unwrap();
    let seconds = |t: Instant| t.unix_seconds() - origin;
    let label = |n: i64| {
        format!(
            "000101{:02}T{:02}{:02}{:02}",
            1 + n / 86400,
            n / 3600 % 24,
            n / 60 % 60,
            n % 60
        )
    };
    let mut proof = String::from(
        "import CollisionReplay\nnamespace Occura.CollisionCertificate\nopen CollisionReplay\n",
    );
    let at = 86400;
    for (d, clock) in [(1, 0), (1800, 899), (3600, 3599), (86399, 86398)] {
        let changes = [Transition {
            at: tick(at),
            offset: d as i32,
        }];
        let zone = Zone::new("Test", "fixture", 0, &changes).unwrap();
        let seed = at + clock;
        for count in [2, 3] {
            for (case, labels) in [
                vec![],
                vec![seed],
                vec![seed + d],
                vec![seed + d + d],
                vec![seed, seed + d + d],
                vec![seed + d, seed],
            ]
            .into_iter()
            .enumerate()
            {
                let mut source = format!(
                    "DTSTART;TZID=Test:{}\nRRULE:FREQ=SECONDLY;INTERVAL={d};COUNT={count}",
                    label(seed)
                );
                if !labels.is_empty() {
                    let list = labels
                        .iter()
                        .copied()
                        .map(label)
                        .collect::<Vec<_>>()
                        .join(",");
                    write!(source, "\nEXDATE;TZID=Test:{list}").unwrap();
                }
                let schedule = Schedule::parse(&source).unwrap();
                let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
                for resume in [false, true] {
                    for work in [count - 1, count, usize::MAX] {
                        let limits = Limits { items: 1, work };
                        let window = tick(seed)..tick(seed + 3 * d + 1);
                        let result = if resume {
                            plan.resume(window, tick(seed), limits)
                        } else {
                            plan.between(window, limits)
                        };
                        let observed = match result {
                            Err(Error::BudgetExceeded) => "none".to_owned(),
                            Err(e) => panic!("{source} resume={resume} work={work}: {e:?}"),
                            Ok(page) => {
                                let items: Vec<_> = page.items.into_iter().map(seconds).collect();
                                let cursor = page.more.map_or_else(
                                    || "none".to_owned(),
                                    |t| format!("some ({})", seconds(t)),
                                );
                                format!("some ({items:?}, {cursor})")
                            }
                        };
                        writeln!(proof,
                            "theorem gap_{d}_{count}_{case}_{resume}_{work} :
    certified {at} {d} {clock} {labels:?} {resume} {} {work} ({observed}) := by
  exact certify _ _ _ _ _ _ _ _ (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) rfl",count==3).unwrap();
                    }
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem gap_").count(), 288);
    proof.push_str("end Occura.CollisionCertificate\n");
    proof
}
// Replay the native public API without the Kani date or set models.
// Emit observations only. Lean computes the expected page independently.
fn native_pages(proof: &mut String) {
    use occura::recurrence::{Error, Instant, Limits, Schedule};
    use std::fmt::Write;
    let tick = |n: u8| format!("00010101T0000{n:02}Z").parse::<Instant>().unwrap();
    let origin = tick(0).unix_seconds();
    let seconds = |t: Instant| t.unix_seconds() - origin;
    proof.push_str(
        "def observePage : Outcome → Option (Option (List Int × Option Int))\n  | .budget => some none\n  | .done xs => some (some (Page.page 1 xs))\n  | .failure _ => none\n",
    );
    for (minute, freq) in [(false, "SECONDLY"), (true, "MINUTELY")] {
        for count in [1, 2] {
            for exclude in [false, true] {
                for add in [false, true] {
                    let mut text = format!(
                        "DTSTART:00010101T000000Z\nRRULE:FREQ={freq};BYSECOND=2,0;COUNT={count}"
                    );
                    if exclude {
                        text.push_str("\nEXDATE:00010101T000002Z");
                    }
                    if add {
                        text.push_str("\nRDATE:00010101T000003Z");
                    }
                    let schedule = Schedule::parse(&text).unwrap();
                    let plan = schedule.compile().unwrap();
                    for past in [false, true] {
                        for work in [0, 1, 2, 3, 4, usize::MAX] {
                            let limits = Limits { items: 1, work };
                            let window = tick(1)..tick(4);
                            let result = if past {
                                plan.resume(window, tick(2), limits)
                            } else {
                                plan.between(window, limits)
                            };
                            let observed = match result {
                                Err(Error::BudgetExceeded) => "none".to_owned(),
                                Err(e) => panic!("{text} past={past} work={work}: {e:?}"),
                                Ok(page) => {
                                    let items: Vec<_> =
                                        page.items.into_iter().map(seconds).collect();
                                    let cursor = page.more.map_or_else(
                                        || "none".to_owned(),
                                        |t| format!("some ({})", seconds(t)),
                                    );
                                    format!("some ({items:?}, {cursor})")
                                }
                            };
                            writeln!(proof,
                                "theorem native_{minute}_{count}_{exclude}_{add}_{past}_{work} :
    observePage (pageOracle {minute} {past} {count} {exclude} {add} {work}) = some ({observed}) := by rfl").unwrap();
                        }
                    }
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem native_").count(), 192);
}

// Check the whole minute as one ordered observation per plan and budget.
// No expected answer or cost calculation is shared with the Rust harness.
fn native_offset_points(proof: &mut String) {
    use occura::recurrence::{Error, Instant, Schedule};
    use std::fmt::Write;
    for last in [false, true] {
        let position = if last { ";BYSETPOS=-1" } else { "" };
        let input =
            format!("DTSTART:00010101T000002Z\nRRULE:FREQ=MINUTELY;COUNT=1;BYSECOND=0,2{position}");
        let schedule = Schedule::parse(&input).unwrap();
        let plan = schedule.compile().unwrap();
        for work in [0, 1, 2, usize::MAX] {
            let mut observations = Vec::new();
            for second in 0..60 {
                let tick = format!("00010101T0000{second:02}Z")
                    .parse::<Instant>()
                    .unwrap();
                observations.push(match plan.matches(tick, work) {
                    Ok(true) => "some true",
                    Ok(false) => "some false",
                    Err(Error::BudgetExceeded) => "none",
                    Err(e) => panic!("{input} second={second} work={work}: {e:?}"),
                });
            }
            writeln!(
                proof,
                "theorem offset_{last}_{work} :
    (List.range 60).map (fun t : Nat => OffsetSeed.point {last} t {work}) = [{}] := by rfl",
                observations.join(", ")
            )
            .unwrap();
        }
    }
    assert_eq!(proof.matches("theorem offset_").count(), 8);
}

fn filtered_certificate() -> String {
    use filtered_oracle::{decision, Decision};
    use std::fmt::Write;
    let mut proof = String::from(
        "import OffsetSeed\nnamespace Occura.FilteredCertificate\nopen Filtered Work\n",
    );
    for minute in [false, true] {
        for count in [1, 2] {
            for exclude in [false, true] {
                for add in [false, true] {
                    for work in 0..=4 {
                        let expected = match decision(minute, count, exclude, add, work) {
                            Decision::Budget => ".budget",
                            Decision::Second => ".done [2]",
                            Decision::Addition => ".done [3]",
                            Decision::Exhausted => ".done []",
                        };
                        let budget = if work == 4 {
                            "4 ≤ w".to_string()
                        } else {
                            format!("w = {work}")
                        };
                        writeln!(proof,
                        "theorem case_{minute}_{count}_{exclude}_{add}_{work} (w : Nat) (_budget : {budget}) :
    oracle {minute} {count} {exclude} {add} w = {expected} := by
  unfold oracle
  grind").unwrap();
                    }
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem case_").count(), 80);
    native_pages(&mut proof);
    native_offset_points(&mut proof);
    proof.push_str("end Occura.FilteredCertificate\n");
    proof
}

fn decoder_certificate(out: &Path) -> String {
    use occura::recurrence::{Error, RRule, Reason};
    use std::fmt::Write;
    let mut proof = String::from(
        "import DecoderReplay
import BoundRule
namespace Occura.DecoderCertificate
open RawRule RuleDecoder
def classify (text : String) : Nat :=
  match ValidatedRule.parse false (ascii text) with
  | .ok _ => 0
  | .error (.token _ (.decoder .leap)) => 1
  | .error (.token _ (.decoder .unknown)) => 2
  | .error .missingFrequency => 4
  | .error (.incompatible .bounds) => 5
  | .error (.incompatible .weeklyDay) => 6
  | .error (.incompatible .ordinalDay) => 7
  | .error (.incompatible .weekNumber) => 8
  | .error (.incompatible .yearDay) => 9
  | .error (.incompatible .lonePosition) => 10
  | .error (.token _ (.duplicate _)) => 11
  | .error _ => 3
def anchor (basis : RuleShape.Basis) (text : String) : Option (Option RuleShape.BindError) :=
  match BoundRule.bind basis 62135596800 (ascii text) with
  | .ok _ => some none
  | .error (.anchor e) => some (some e)
  | .error (.invalid _) => none
",
    );
    let mut index = 0;
    let mut successes = Vec::new();
    for (key, samples) in [
        (
            "freq",
            "secondly minutely hourly daily weekly monthly yearly bad",
        ),
        ("count", "0 1 2147483647 2147483648 +1"),
        ("interval", "01 0 -1"),
        (
            "until",
            "20240229 20230229 20240101t010203 20240101t010203z 20240101t010260z",
        ),
        ("bymonth", "1,12 0 +1 13"),
        ("bymonthday", "-31,+31 0 32"),
        ("byweekno", "-53,53 0 54"),
        ("byyearday", "-366,366 0 367"),
        ("bysetpos", "-366,366 0 367"),
        ("byday", "mo,-53su +1fr 0mo 54tu xx"),
        ("wkst", "mo su 1mo xx"),
        ("byhour", "0,23 24 60"),
        ("byminute", "0,59 60 1,,2"),
        ("bysecond", "0,59 60 61 60,x x,60"),
        ("unknown", "1"),
    ] {
        for sample in samples.split_whitespace() {
            let prefix = match key {
                "freq" => "",
                "bysetpos" => "freq=yearly;bymonth=1;",
                _ => "freq=yearly;",
            };
            let text = format!("{prefix}{key}={sample}");
            let category = match RRule::parse(&text) {
                Ok(_) => {
                    successes.push(text.clone());
                    0
                }
                Err(Error::Unsupported(Reason::LeapSecond)) => 1,
                Err(Error::Unsupported(Reason::RulePart)) => 2,
                Err(Error::Invalid(_)) => 3,
                other => panic!("{text} {other:?}"),
            };
            writeln!(
                proof,
                "theorem sample{index} : classify {text:?} = {category} := by decide"
            )
            .unwrap();
            index += 1;
        }
    }
    for (i, text) in [
        "count=1",
        "count=1;until=20250101",
        "freq=daily;count=1;until=20250101",
        "freq=weekly;bymonthday=-1;byday=1mo",
        "freq=yearly;byweekno=3;byday=mo,-1fr",
        "freq=daily;byweekno=3;byday=mo,2fr",
        "freq=monthly;byweekno=2;byyearday=1",
        "freq=weekly;byyearday=1",
        "freq=hourly;bysetpos=-1",
        "freq=daily;count=1;until=20250101;bysecond=60",
        "freq=monthly;byweekno=2;freq=daily",
        "freq=weekly;bymonthday=2;unknown=x",
    ]
    .iter()
    .enumerate()
    {
        let category = match RRule::parse(text).unwrap_err() {
            Error::Invalid(Reason::DuplicateRulePart) => 11,
            Error::Invalid(Reason::MissingFrequency) => 4,
            Error::Invalid(Reason::CountWithUntil) => 5,
            Error::Invalid(Reason::WeeklyMonthDay) => 6,
            Error::Invalid(Reason::OrdinalWeekday) => 7,
            Error::Invalid(Reason::WeekNumberFrequency) => 8,
            Error::Invalid(Reason::YearDayFrequency) => 9,
            Error::Invalid(Reason::PositionAlone) => 10,
            Error::Unsupported(Reason::LeapSecond) => 1,
            Error::Unsupported(Reason::RulePart) => 2,
            e => panic!("{text} {e:?}"),
        };
        writeln!(
            proof,
            "theorem conflict{i} : classify {text:?} = {category} := by decide"
        )
        .unwrap();
    }
    // January 1, 1970 was Thursday. Every successful sample is synchronized.
    for (i, (basis, text)) in [
        ("date", "FREQ=DAILY;BYSECOND=60"),
        ("date", "FREQ=DAILY;BYHOUR=12;BYDAY=TH;BYSETPOS=1"),
        ("date", "FREQ=DAILY;BYMINUTE=9;BYSETPOS=1"),
        ("date", "FREQ=HOURLY"),
        ("date", "FREQ=SECONDLY;UNTIL=19691231"),
        ("date", "FREQ=DAILY;UNTIL=19700101"),
        ("date", "FREQ=DAILY;UNTIL=19700101T000000Z"),
        ("utc", "FREQ=DAILY;UNTIL=19700101T000000Z"),
        ("utc", "FREQ=DAILY;UNTIL=19691231T235959Z"),
        ("utc", "FREQ=DAILY;UNTIL=19700101T000000"),
        ("floating", "FREQ=DAILY;UNTIL=19700101T000000"),
        ("floating", "FREQ=DAILY;UNTIL=19691231T235959"),
        ("floating", "FREQ=DAILY;UNTIL=19700101T000000Z"),
        ("zoned", "FREQ=DAILY;UNTIL=19691231T235959Z"),
        ("zoned", "FREQ=DAILY;UNTIL=19700101T000000"),
        ("zoned", "FREQ=DAILY;UNTIL=19700101"),
    ]
    .iter()
    .enumerate()
    {
        let anchor = match *basis {
            "date" => "DTSTART;VALUE=DATE:19700101",
            "utc" => "DTSTART:19700101T000000Z",
            "floating" => "DTSTART:19700101T000000",
            "zoned" => "DTSTART;TZID=Test:19700101T000000",
            _ => unreachable!(),
        };
        let rule = format!("RRULE:{text}");
        let parse = |s: &str| match occura::recurrence::Schedule::parse(s) {
            Ok(schedule) => {
                assert_eq!(schedule.rule().unwrap().source(), *text);
                "accepted"
            }
            Err(Error::Invalid(Reason::UntilType)) => "mismatch",
            Err(Error::Invalid(Reason::UntilBeforeStart)) => "before",
            Err(Error::Unsupported(Reason::SubdailyDate)) => "subdaily",
            Err(Error::Invalid(Reason::PositionWithoutDate)) => "noDateSelector",
            other => panic!("{s} {other:?}"),
        };
        let result = parse(&format!("{anchor}\n{rule}"));
        assert_eq!(result, parse(&format!("{rule}\n{anchor}")));
        let expected = if result == "accepted" {
            "none".to_owned()
        } else {
            format!("some .{result}")
        };
        writeln!(
            proof,
            "theorem bind{i} : anchor .{basis} {text:?} = some ({expected}) := by decide"
        )
        .unwrap();
    }
    // Probe private fields with the same parser source in a standalone crate.
    let binary = out.join("decoder_trace");
    assert!(Command::new("rustc")
        .args(["--edition=2021", "-Dwarnings", "decoder_trace.rs", "-o"])
        .arg(&binary)
        .status()
        .unwrap()
        .success());
    successes.extend(
        [
            "byhour=23,01,1;byminute=59,0,59;bysecond=7,6,07;freq=daily",
            "byday=su,-2mo,1fr,mo,+1fr;freq=monthly;wkst=we;interval=03",
            "count=4;byweekno=53,-1,53;bymonth=12,1,12;byday=tu,mo;freq=yearly",
            "bysetpos=2,-1,+2;freq=yearly;byyearday=366,-3,366;bymonthday=31,-2,31",
            "freq=yearly;until=19700101t000000z;bysecond=0;wkst=su",
        ]
        .map(String::from),
    );
    for text in &successes {
        assert_eq!(RRule::parse(text).unwrap().source(), text);
    }
    let output = Command::new(binary).args(&successes).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let traces = String::from_utf8(output.stdout).unwrap();
    assert_eq!(traces.lines().count(), successes.len());
    for (i, (text, fields)) in successes.iter().zip(traces.lines()).enumerate() {
        let slots: Vec<Vec<i64>> = serde_json::from_str(fields).unwrap();
        assert_eq!(slots.len(), 14);
        writeln!(
            proof,
            "theorem fields{i} : DecoderReplay.snapshot {text:?} = some {slots:?} := by decide"
        )
        .unwrap();
    }
    proof.push_str("end Occura.DecoderCertificate\n");
    proof
}

// Inputs only. Rust supplies every value and Lean evaluates its own model.
// Each list covers the branches, their boundaries and the edges of the
// precondition. The Lean names of the policies are the case labels.
fn scalar_cases() -> Vec<String> {
    let mut cases = Vec::new();
    // A period holds at most 366 days of seconds. The parser admits positions
    // 1 through 366 of either sign. The helper also takes 0 and all of i16.
    for size in [0, 1, 2, 7, 28, 31, 365, 366, 367, 86_400, 31_622_400] {
        let edges = [0, 1, 2, 366, 367, 32_767, size - 1, size, size + 1];
        let positions: BTreeSet<i64> = edges
            .into_iter()
            .flat_map(|p| [p, -p])
            .chain([-32_768])
            .filter(|&p| i16::try_from(p).is_ok())
            .collect();
        cases.extend(positions.iter().map(|p| format!("rank {size} {p}")));
    }

    let gaps = ["skip", "forward", "backward", "boundary", "reject"];
    let folds = ["earlier", "later", "both", "skip", "reject"];
    // The last label before a run of missing or repeated labels, the first,
    // one inside, the last, and the first label after it.
    let labels = |t: i64, a: i64, b: i64| {
        let (lo, hi) = (t + a.min(b), t + a.max(b));
        BTreeSet::from([lo - 1, lo, (lo + hi) / 2, hi - 1, hi])
    };
    // All 25 policy pairs across an hour gained and an hour lost.
    let t = 1_000_000;
    for (a, b) in [(0, 3600), (3600, 0)] {
        for l in labels(t, a, b) {
            for gap in gaps {
                for fold in folds {
                    cases.push(format!("resolve {gap} {fold} {t} {a} {b} {l}"));
                }
            }
        }
    }
    // Each gap and overlap policy once at other shifts: negative offsets,
    // half an hour, one second, no change, the widest zone offsets, and an
    // instant of zero or below.
    for (t, a, b) in [
        (63_865_346_400, -18_000, -14_400),
        (63_866_556_000, -14_400, -18_000),
        (0, -900, 900),
        (0, 900, -900),
        (86_400, 0, 1),
        (86_400, 1, 0),
        (86_400, 3600, 3600),
        (-28_800, 36_000, 39_600),
        (315_537_897_599, -86_399, 86_399),
        (315_537_897_599, 86_399, -86_399),
    ] {
        for l in labels(t, a, b) {
            for (gap, fold) in gaps.into_iter().zip(folds) {
                cases.push(format!("resolve {gap} {fold} {t} {a} {b} {l}"));
            }
        }
    }
    // The last labels whose two images fit in i64.
    let (min, max) = (i64::MIN, i64::MAX);
    let (small, large) = (i64::from(i32::MIN), i64::from(i32::MAX));
    for (t, a, b, l) in [
        (0, 0, 0, min),
        (0, 0, 0, max),
        (min, 1, 0, min + 1),
        (max, 0, -1, max - 1),
        (0, large, 0, min + large),
        (0, 0, large, min + large),
        (0, small, 0, max + small),
        (0, 0, small, max + small),
        (min, 0, large, min + large),
        (max, small, 0, max + small),
        (0, small, large, 0),
        (0, large, small, 0),
    ] {
        for (gap, fold) in gaps.into_iter().zip(folds) {
            cases.push(format!("resolve {gap} {fold} {t} {a} {b} {l}"));
        }
    }

    // Month 13 is the cron caller's end of December. Month 0 adds nothing.
    // Leap, common, century and 400-year cases on both sides of year 0.
    for year in [
        1,
        4,
        100,
        400,
        1900,
        2000,
        2023,
        2024,
        9999,
        0,
        -1,
        -4,
        -100,
        -400,
        i32::MIN,
        i32::MAX,
    ] {
        cases.extend((0..=13).map(|month| format!("before {year} {month}")));
    }

    // The widest stride is the largest INTERVAL times a week.
    let end = 315_537_897_600_i64;
    let widest = 2_147_483_647_i64 * 604_800;
    for seed in [-7, 0, 5, end - 1] {
        for stride in [1, 2, 60, 604_800, widest] {
            let lowers = BTreeSet::from([
                seed - stride,
                seed - 1,
                seed,
                seed + 1,
                seed + stride - 1,
                seed + stride,
                seed + stride + 1,
                seed + 3 * stride - 1,
                seed + 3 * stride,
                seed + 3 * stride + 1,
                end,
            ]);
            cases.extend(
                lowers
                    .iter()
                    .map(|lower| format!("first {seed} {lower} {stride}")),
            );
        }
    }
    // The precondition is stride > 0, and past the seed also
    // lower - seed + stride <= i64::MAX. Take equality, and the opposite
    // extremes where the difference is never formed.
    for (seed, lower, stride) in [
        (0, max - 1, 1),
        (-1, max - 2, 1),
        (min, -2, 1),
        (0, 1, max - 1),
        (0, max / 2, max / 2 + 1),
        (max, min, 1),
        (max, min, max),
        (min, min, max),
        (max, max, max),
    ] {
        cases.push(format!("first {seed} {lower} {stride}"));
    }

    // Both sides of every leap term, on both sides of year 0.
    for step in [4, 100, 400] {
        for n in [-2 * step, -step, step, 2 * step] {
            cases.extend((n - 1..=n + 1).map(|year| format!("jan {year}")));
        }
    }
    for year in [
        -2,
        -1,
        0,
        1,
        2,
        1970,
        2000,
        2001,
        9999,
        10_000,
        i32::MIN,
        i32::MAX,
    ] {
        cases.push(format!("jan {year}"));
    }
    cases
}

fn scalar_certificate(out: &Path) -> String {
    use std::fmt::Write;
    // `include!` rejects inner documentation, so make it plain comments.
    let period = out.join("scalar_period.rs");
    let source = fs::read_to_string("../src/recurrence/period.rs").unwrap();
    let plain: String = source
        .lines()
        .map(|line| match line.strip_prefix("//!") {
            Some(text) => format!("//{text}\n"),
            None => format!("{line}\n"),
        })
        .collect();
    fs::write(&period, plain).unwrap();
    let binary = out.join("scalar_trace");
    assert!(Command::new("rustc")
        .args(["--edition=2021", "-Dwarnings", "scalar_trace.rs", "-o"])
        .arg(&binary)
        .env("OCCURA_PERIOD", &period)
        .status()
        .unwrap()
        .success());
    let cases = scalar_cases();
    let distinct: BTreeSet<_> = cases.iter().collect();
    assert_eq!(distinct.len(), cases.len());
    let output = Command::new(binary).args(&cases).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let values = String::from_utf8(output.stdout).unwrap();
    assert_eq!(values.lines().count(), cases.len());

    let mut proof = String::from(
        "import PreparedVisits\nimport Resolution\nimport Civil\nimport Series\nimport Optimization\nnamespace Occura.ScalarCertificate\n",
    );
    for (i, (case, value)) in cases.iter().zip(values.lines()).enumerate() {
        let (name, inputs) = case.split_once(' ').unwrap();
        let terms: Vec<_> = inputs
            .split(' ')
            .map(|x| match x.parse::<i64>() {
                Ok(n) => format!("({n})"),
                Err(_) => format!(".{x}"),
            })
            .collect();
        let terms = terms.join(" ");
        // rankContract quantifies over every natural number, so it has no
        // decision procedure. Decide the model's rank, whose contract
        // PreparedVisits.translation proves for all sizes and positions.
        let (statement, check) = match name {
            "rank" => (
                format!("Positions.rankContract {terms} ({value})"),
                format!("(show PreparedVisits.rank {terms} = {value} by decide) ▸ PreparedVisits.translation {terms}"),
            ),
            "resolve" => (
                format!("Resolution.resolve {terms} = {value}"),
                "by rfl".into(),
            ),
            "before" => (
                format!("Civil.before {terms} = {value}"),
                "by decide".into(),
            ),
            "first" => (
                format!("Optimization.firstIndex {terms} = {value}"),
                "by decide".into(),
            ),
            "jan" => (format!("Series.jan {terms} = {value}"), "by decide".into()),
            _ => unreachable!(),
        };
        writeln!(proof, "theorem {name}_{i} : {statement} := {check}").unwrap();
    }
    for (name, count) in [
        ("rank", 160),
        ("resolve", 525),
        ("before", 224),
        ("first", 204),
        ("jan", 48),
    ] {
        assert_eq!(
            proof.matches(&format!("theorem {name}_")).count(),
            count,
            "{name}"
        );
    }
    proof.push_str("end Occura.ScalarCertificate\n");
    proof
}

#[test]
#[ignore = "requires the Lean toolchain pinned in formal/"]
fn check_proofs() {
    let formal = Path::new("../formal").canonicalize().unwrap();
    let out = formal.parent().unwrap().join("design/target/proofs");
    fs::create_dir_all(&out).unwrap();
    let prefix = Command::new("lean")
        .current_dir(&formal)
        .arg("--print-prefix")
        .output()
        .unwrap();
    assert!(prefix.status.success());
    let bin = Path::new(String::from_utf8(prefix.stdout).unwrap().trim()).join("bin");
    let tool = |name: &str| {
        let mut cmd = Command::new(bin.join(name));
        cmd.current_dir(&formal).env("LEAN_PATH", &out);
        cmd
    };
    let modules = [
        "Gregorian",
        "Occurrences",
        "Sources",
        "Periods",
        "Series",
        "Denotation",
        "Optimization",
        "DenseSeek",
        "January",
        "Civil",
        "WeekNumber",
        "Candidates",
        "Normalization",
        "RuleShape",
        "PartScan",
        "RawRule",
        "DateSelection",
        "MonthSum",
        "DateBounds",
        "Clock",
        "Assembly",
        "DateTime",
        "BasicUTC",
        "Positive",
        "SelectorToken",
        "WeekdayToken",
        "SelectorList",
        "ClockSelector",
        "ClockList",
        "RuleDecoder",
        "ValidatedRule",
        "BoundRule",
        "DecoderReplay",
        "DecoderCertificate",
        "Transitions",
        "Resolution",
        "ZoneTable",
        "Spans",
        "Relevance",
        "TransitionSeek",
        "CronCycle",
        "Temporal",
        "TemporalCron",
        "Page",
        "Collector",
        "PointMinimum",
        "Query",
        "Horizon",
        "Window",
        "Dynamic",
        "Nominal",
        "Streaming",
        "Product",
        "Axes",
        "Fields",
        "Clipping",
        "Positions",
        "StartRule",
        "ParsedEvaluation",
        "Work",
        "Debit",
        "FirstError",
        "BudgetQuery",
        "Seek",
        "Ranked",
        "Filtered",
        "WeekdayCycle",
        "OffsetSeed",
        "Pagination",
        "ZonedPages",
        "ZonedCompile",
        "ZonedExplicit",
        "ExplicitReplay",
        "ExplicitCertificate",
        "ZonedHorizon",
        "ZonedPoints",
        "ParsedZone",
        "PreparedVisits",
        "ScalarCertificate",
        "CalendarSeek",
        "CalendarProbe",
        "CalendarTraversal",
        "ParsedRank",
        "RankedDates",
        "RankedPoints",
        "RankedWindow",
        "ZonedWindow",
        "CollectorLoop",
        "CollectorCounters",
        "RankedCounters",
        "RankedCertificate",
        "CollisionReplay",
        "CollisionCertificate",
        "FilteredCertificate",
        "CivilCertificate",
    ];
    let mut expected = BTreeSet::new();
    for m in modules {
        let file = format!("{m}.lean");
        let generated = match m {
            "DecoderCertificate" => Some(decoder_certificate(&out)),
            "CivilCertificate" => Some(civil_certificate()),
            "ExplicitCertificate" => Some(explicit_certificate()),
            "CollisionCertificate" => Some(collision_certificate()),
            "FilteredCertificate" => Some(filtered_certificate()),
            "RankedCertificate" => Some(ranked_certificate()),
            "ScalarCertificate" => Some(scalar_certificate(&out)),
            _ => None,
        };
        let root = if let Some(proof) = generated {
            fs::write(out.join(&file), proof).unwrap();
            &out
        } else {
            &formal
        };
        assert!(tool("lean")
            .current_dir(root)
            .args(["-DwarningAsError=true", "-o"])
            .arg(out.join(format!("{m}.olean")))
            .arg(&file)
            .status()
            .unwrap()
            .success());
        // Core files use a single fully qualified namespace and one
        // top-level 'theorem NAME' header per proof.
        let source = fs::read_to_string(root.join(file)).unwrap();
        let mut ns = "";
        for line in source.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("namespace ") {
                ns = name;
            }
            if let Some(header) = line.strip_prefix("theorem ") {
                expected.insert(format!(
                    "{ns}.{}",
                    header.split_whitespace().next().unwrap()
                ));
            }
        }
    }
    assert!(expected.len() >= 2878);
    assert!(tool("leanchecker")
        .args(modules)
        .status()
        .unwrap()
        .success());
    let export = out.join("core.ndjson");
    assert!(tool("leanexport")
        .args(modules)
        .arg("--")
        .args(&expected)
        .stdout(File::create(&export).unwrap())
        .status()
        .unwrap()
        .success());
    // Check coverage and reject undeclared assumptions, including sorryAx.
    let mut names = HashMap::from([(0, String::new())]);
    let qualified = |id: &Value| id.as_u64().unwrap();
    for row in BufReader::new(File::open(&export).unwrap()).lines() {
        let v: Value = serde_json::from_str(&row.unwrap()).unwrap();
        if let Some(s) = v.get("str") {
            let parent = &names[&qualified(&s["pre"])];
            let leaf = s["str"].as_str().unwrap();
            names.insert(
                qualified(&v["in"]),
                if parent.is_empty() {
                    leaf.into()
                } else {
                    format!("{parent}.{leaf}")
                },
            );
        }
        if let Some(n) = v.get("num") {
            names.insert(
                qualified(&v["in"]),
                format!("{}.{}", names[&qualified(&n["pre"])], n["i"]),
            );
        }
        if let Some(a) = v.get("axiom") {
            let name = &names[&qualified(&a["name"])];
            assert!(
                matches!(name.as_str(), "propext" | "Classical.choice" | "Quot.sound"),
                "unexpected axiom {name}"
            );
        }
        if let Some(t) = v.get("thm") {
            expected.remove(&names[&qualified(&t["name"])]);
        }
    }
    assert!(expected.is_empty(), "missing proofs {expected:?}");
    assert!(tool("con-ron")
        .arg("--verified")
        .arg(export)
        .status()
        .unwrap()
        .success());
}

// A change detector for the manual transcription in Positions.lean.
// Recheck the abstraction against the updated function before refreshing.
#[test]
fn position_collection_source() {
    let source = include_str!("../src/recurrence/period.rs");
    let expected = r#"fn collect_positions(size: usize, requested: &[i16]) -> (Vec<usize>, usize) {
    // Only omission falls back to the whole period. An explicit selector
    // whose ranks are all out of range has iteration length zero.
    if requested.is_empty() {
        return (Vec::new(), size);
    }
    let mut ranks: Vec<_> = requested
        .iter()
        .filter_map(|&p| position_rank(size, p))
        .collect();
    ranks.sort_unstable();
    ranks.dedup();
    let count = ranks.len();
    (ranks, count)
}"#;
    assert_eq!(source.matches("fn collect_positions(").count(), 1);
    assert!(
        source.contains(expected),
        "review Positions.collectPositions"
    );
}
