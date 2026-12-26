//! Conformance vectors and self-checks for the `temporal-calendar-v1` profile.
//!
//! `temporal_reference.rs` is an independent model of `docs/temporal.md`. The
//! vectors spell out expected instants by hand from the document and a
//! calendar. Each vector checks the model and Occura against the same
//! expectation, and the properties at the end compare the two on generated
//! input. Set `TEMPORAL_MODEL_ONLY=1` to run the model alone.
#[allow(dead_code)]
mod kit;
#[path = "temporal_production.rs"]
mod production;
#[path = "temporal_reference.rs"]
#[allow(dead_code)]
mod reference;
#[allow(dead_code)]
mod set_cases;

use occura::recurrence::temporal::Interval;
use occura::recurrence::{Error, Instant, LocalDateTime, Next};
use production::{inst, pages, production_calendar, production_spec, with_plan, WORK};
use proptest::prelude::*;
use reference as r;
use reference::{
    RefCalendar, RefError, RefFault, RefGap, RefOverlap, RefRange, RefSpec, RefZone, LAST_INSTANT,
};
use std::ops::Range;

type Policy = Option<(RefGap, RefOverlap)>;

const NY: Option<&str> = Some("America/New_York");
const AUCKLAND: Option<&str> = Some("Pacific/Auckland");
const LORD_HOWE: Option<&str> = Some("Australia/Lord_Howe");
const APIA: Option<&str> = Some("Pacific/Apia");

// ------------------------------------------------------------------ helpers

/// Unix seconds of an RFC 3339 instant written with `Z`.
fn at(text: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%SZ")
        .unwrap()
        .and_utc()
        .timestamp()
}

fn ats(texts: &[&str]) -> Vec<i64> {
    texts.iter().map(|t| at(t)).collect()
}

fn win(from: &str, to: &str) -> Range<i64> {
    at(from)..at(to)
}

fn rg(start: i32, end: i32, step: i32) -> RefRange {
    RefRange { start, end, step }
}

fn one(v: i32) -> Vec<RefRange> {
    vec![rg(v, 0, 0)]
}

/// Midnight every day.
fn daily() -> RefCalendar {
    RefCalendar {
        second: one(0),
        minute: one(0),
        hour: one(0),
        day_of_month: vec![rg(1, 31, 1)],
        month: vec![rg(1, 12, 1)],
        year: vec![],
        day_of_week: vec![rg(0, 6, 1)],
        comment: String::new(),
    }
}

fn daily_at(h: i32, m: i32) -> RefCalendar {
    RefCalendar {
        hour: one(h),
        minute: one(m),
        ..daily()
    }
}

fn hourly() -> RefCalendar {
    RefCalendar {
        hour: vec![rg(0, 23, 1)],
        ..daily()
    }
}

fn every_second() -> RefCalendar {
    RefCalendar {
        second: vec![rg(0, 59, 1)],
        minute: vec![rg(0, 59, 1)],
        ..hourly()
    }
}

fn cal(c: RefCalendar) -> RefSpec {
    RefSpec {
        calendars: vec![c],
        ..RefSpec::default()
    }
}

fn every(every: i64, phase: i64) -> RefSpec {
    RefSpec {
        intervals: vec![(every, phase)],
        ..RefSpec::default()
    }
}

/// Enumeration and membership, in the model and in Occura, must give `want`.
/// Membership is probed at each expected instant and one second either side.
#[track_caller]
fn check(spec: &RefSpec, zone: Option<&str>, policy: Policy, window: Range<i64>, want: &[i64]) {
    assert_eq!(r::validate(spec), Ok(()));
    assert_eq!(r::occurrences(spec, zone, policy, window.clone()), want);
    if !model_only() {
        with_plan(spec, zone, policy, |plan| {
            assert_eq!(pages(plan, &window, 7), want, "occura");
            for &w in want {
                for t in [w - 1, w, w + 1] {
                    if window.contains(&t) {
                        assert_eq!(
                            plan.matches(inst(t), WORK).unwrap(),
                            want.contains(&t),
                            "occura membership at {t}"
                        );
                    }
                }
            }
        });
    }
    for &w in want {
        for t in [w - 1, w, w + 1] {
            if window.contains(&t) {
                assert_eq!(
                    r::is_occurrence(spec, zone, policy, t),
                    want.contains(&t),
                    "membership at {t}"
                );
            }
        }
    }
}

#[track_caller]
fn absent(spec: &RefSpec, zone: Option<&str>, policy: Policy, instants: &[&str]) {
    for text in instants {
        assert!(!r::is_occurrence(spec, zone, policy, at(text)), "{text}");
    }
    if !model_only() {
        with_plan(spec, zone, policy, |plan| {
            for text in instants {
                assert!(
                    !plan.matches(inst(at(text)), WORK).unwrap(),
                    "occura {text}"
                );
            }
        });
    }
}

// ------------------------------------------------------------------ production

/// Set TEMPORAL_MODEL_ONLY=1 to run against the model alone.
fn model_only() -> bool {
    std::env::var_os("TEMPORAL_MODEL_ONLY").is_some()
}

/// Model and Occura must classify the spec as `want`.
#[track_caller]
fn classify(spec: &RefSpec, want: Result<(), RefError>) {
    assert_eq!(r::validate(spec), want, "model");
    if model_only() {
        return;
    }
    let got = match production_spec(spec) {
        Ok(_) => Ok(()),
        Err(Error::Invalid(_)) => Err(RefError::Invalid),
        Err(Error::InputLimit) => Err(RefError::InputLimit),
        Err(other) => panic!("occura: {other:?}"),
    };
    assert_eq!(got, want, "occura");
}

// ------------------------------------------------------------------ vectors

#[test]
fn utc_daily_nine() {
    // 2025-01-01T09:00:00Z is 1735722000, and each day adds 86400.
    check(
        &cal(daily_at(9, 0)),
        None,
        None,
        win("2025-01-01T00:00:00Z", "2025-01-04T00:00:00Z"),
        &[1_735_722_000, 1_735_808_400, 1_735_894_800],
    );
}

#[test]
fn stepped_ranges() {
    // Hours 8, 12, 16 (20 is past 17); minute 10 alone.
    let c = RefCalendar {
        hour: vec![rg(8, 17, 4)],
        minute: one(10),
        ..daily()
    };
    check(
        &cal(c),
        None,
        None,
        win("2025-01-01T00:00:00Z", "2025-01-02T00:00:00Z"),
        &ats(&[
            "2025-01-01T08:10:00Z",
            "2025-01-01T12:10:00Z",
            "2025-01-01T16:10:00Z",
        ]),
    );
    // A zero step is one.
    let c = RefCalendar {
        hour: vec![rg(1, 3, 0)],
        ..daily()
    };
    check(
        &cal(c),
        None,
        None,
        win("2025-01-01T00:00:00Z", "2025-01-02T00:00:00Z"),
        &ats(&[
            "2025-01-01T01:00:00Z",
            "2025-01-01T02:00:00Z",
            "2025-01-01T03:00:00Z",
        ]),
    );
}

#[test]
fn unset_end_selects_one_value() {
    // `end` 0 is below `start` 5, so the range is 5 alone, whatever the step.
    let c = RefCalendar {
        hour: vec![rg(5, 0, 3)],
        ..daily()
    };
    check(
        &cal(c.clone()),
        None,
        None,
        win("2025-01-01T00:00:00Z", "2025-01-02T00:00:00Z"),
        &ats(&["2025-01-01T05:00:00Z"]),
    );
    assert!(r::calendar_matches_local(&c, at("2025-01-01T05:00:00Z")));
    assert!(!r::calendar_matches_local(&c, at("2025-01-01T08:00:00Z")));
    if !model_only() {
        let calendar = production_calendar(&c).unwrap();
        let hour = |h| LocalDateTime::new(2025, 1, 1, h, 0, 0).unwrap();
        assert!(calendar.matches_local(hour(5)));
        assert!(!calendar.matches_local(hour(8)));
    }
    // A non-zero end below the start is rejected.
    let c = RefCalendar {
        hour: vec![rg(5, 4, 1)],
        ..daily()
    };
    classify(&cal(c), Err(RefError::Invalid));
}

#[test]
fn day_31_skips_short_months() {
    // April has 30 days, so April and May together give 31 May alone.
    let c = RefCalendar {
        day_of_month: one(31),
        month: vec![rg(4, 5, 1)],
        ..daily()
    };
    check(
        &cal(c),
        None,
        None,
        win("2025-04-01T00:00:00Z", "2025-06-01T00:00:00Z"),
        &ats(&["2025-05-31T00:00:00Z"]),
    );
}

#[test]
fn leap_day_up_to_2100() {
    // 2092 and 2096 are leap years; 2100 is not.
    let c = RefCalendar {
        day_of_month: one(29),
        month: one(2),
        ..daily()
    };
    check(
        &cal(c),
        None,
        None,
        win("2092-01-01T00:00:00Z", "2101-01-01T00:00:00Z"),
        &ats(&["2092-02-29T00:00:00Z", "2096-02-29T00:00:00Z"]),
    );
}

#[test]
fn day_of_month_and_day_of_week() {
    // The Fridays the 13th of 2026 are in February, March and November.
    let c = RefCalendar {
        day_of_month: one(13),
        day_of_week: one(5),
        ..daily()
    };
    check(
        &cal(c),
        None,
        None,
        win("2026-01-01T00:00:00Z", "2027-01-01T00:00:00Z"),
        &ats(&[
            "2026-02-13T00:00:00Z",
            "2026-03-13T00:00:00Z",
            "2026-11-13T00:00:00Z",
        ]),
    );
}

#[test]
fn empty_field_matches_nothing() {
    for field in 0..6 {
        let mut c = every_second();
        match field {
            0 => c.second.clear(),
            1 => c.minute.clear(),
            2 => c.hour.clear(),
            3 => c.day_of_month.clear(),
            4 => c.month.clear(),
            _ => c.day_of_week.clear(),
        }
        check(
            &cal(c),
            None,
            None,
            win("2025-01-01T00:00:00Z", "2025-01-02T00:00:00Z"),
            &[],
        );
    }
    check(&RefSpec::default(), None, None, 0..1_000_000, &[]);
}

#[test]
fn explicit_years() {
    // 2030..2032 step 2 is 2030 and 2032.
    let c = RefCalendar {
        day_of_month: one(1),
        month: one(1),
        year: vec![rg(2030, 2032, 2)],
        ..daily()
    };
    check(
        &cal(c),
        None,
        None,
        win("2025-01-01T00:00:00Z", "2040-01-01T00:00:00Z"),
        &ats(&["2030-01-01T00:00:00Z", "2032-01-01T00:00:00Z"]),
    );
}

#[test]
fn intervals_with_phase_and_negative_times() {
    // n * 100 + 7 for n = -2..=1.
    let spec = RefSpec {
        start: Some(-1000),
        ..every(100, 7)
    };
    check(&spec, None, None, -200..200, &[-193, -93, 7, 107]);
    // Without a start the lower bound is the epoch.
    check(&every(100, 7), None, None, -200..200, &[7, 107]);
    // Intervals ignore the zone.
    check(&every(100, 7), LORD_HOWE, None, -200..200, &[7, 107]);
    // Far outside any calendar's range, with an early start. Model only:
    // Occura's instants cover years 1 to 9999, so it has no `start` of
    // i64::MIN and rejects a period longer than that axis.
    if !model_only() {
        assert_eq!(Instant::from_unix(i64::MIN), Err(Error::OutOfRange));
        assert_eq!(Interval::new(1 << 62, 5), Err(Error::OutOfRange));
    }
    let spec = RefSpec {
        start: Some(i64::MIN),
        ..every(1 << 62, 5)
    };
    assert_eq!(
        r::occurrences(&spec, None, None, i64::MIN..0),
        [i64::MIN + 5, -(1 << 62) + 5]
    );
}

#[test]
fn default_lower_bound_is_the_epoch() {
    check(
        &cal(daily()),
        None,
        None,
        win("1969-12-30T00:00:00Z", "1970-01-03T00:00:00Z"),
        &[0, 86_400],
    );
    let spec = RefSpec {
        start: Some(-172_800),
        ..cal(daily())
    };
    // An empty year list selects years before 2000 as well.
    check(
        &spec,
        None,
        None,
        win("1969-12-30T00:00:00Z", "1970-01-02T00:00:00Z"),
        &[-172_800, -86_400, 0],
    );
}

#[test]
fn start_and_end_are_inclusive() {
    let bounded = |start: &str, end: &str| RefSpec {
        start: Some(at(start)),
        end: Some(at(end)),
        ..cal(daily_at(9, 0))
    };
    let w = win("2025-01-01T00:00:00Z", "2025-01-10T00:00:00Z");
    check(
        &bounded("2025-01-02T09:00:00Z", "2025-01-04T09:00:00Z"),
        None,
        None,
        w.clone(),
        &ats(&[
            "2025-01-02T09:00:00Z",
            "2025-01-03T09:00:00Z",
            "2025-01-04T09:00:00Z",
        ]),
    );
    check(
        &bounded("2025-01-02T09:00:01Z", "2025-01-04T08:59:59Z"),
        None,
        None,
        w.clone(),
        &ats(&["2025-01-03T09:00:00Z"]),
    );
    check(
        &bounded("2025-01-04T09:00:00Z", "2025-01-02T09:00:00Z"),
        None,
        None,
        w,
        &[],
    );
}

#[test]
fn upper_bound_cap() {
    assert_eq!(at("2100-12-31T23:59:59Z"), LAST_INSTANT);
    assert_eq!(LAST_INSTANT, 4_133_980_799);
    let w = LAST_INSTANT - 1..LAST_INSTANT + 10;
    let want = [4_133_980_798, 4_133_980_799];
    for base in [cal(every_second()), every(1, 0)] {
        check(&base, None, None, w.clone(), &want);
        let later = RefSpec {
            end: Some(LAST_INSTANT + 5),
            ..base
        };
        check(&later, None, None, w.clone(), &want);
    }
}

#[test]
fn inclusion_year_cap_east_of_utc() {
    // Auckland is at +13 in December: 11:00Z on 31 December is local
    // midnight on 1 January 2101.
    let w = win("2100-12-31T09:00:00Z", "2100-12-31T13:00:00Z");
    check(
        &cal(hourly()),
        AUCKLAND,
        None,
        w,
        &ats(&["2100-12-31T09:00:00Z", "2100-12-31T10:00:00Z"]),
    );
    absent(
        &cal(hourly()),
        AUCKLAND,
        None,
        &["2100-12-31T11:00:00Z", "2100-12-31T12:00:00Z"],
    );
}

#[test]
fn upper_bound_cap_west_of_utc() {
    // New York is at -5. Local 19:00 on 31 December 2100 is 00:00Z in 2101,
    // past the UTC cap although the local year is still 2100.
    check(
        &cal(hourly()),
        NY,
        None,
        win("2100-12-31T22:00:00Z", "2101-01-01T03:00:00Z"),
        &ats(&["2100-12-31T22:00:00Z", "2100-12-31T23:00:00Z"]),
    );
    absent(&cal(hourly()), NY, None, &["2101-01-01T00:00:00Z"]);
}

#[test]
fn exclusion_applies_in_local_year_2101() {
    let w = win("2100-12-31T09:00:00Z", "2100-12-31T13:00:00Z");
    // Local midnight of 2101 in Auckland is 11:00Z.
    let spec = RefSpec {
        excludes: vec![daily()],
        ..every(3600, 0)
    };
    check(
        &spec,
        AUCKLAND,
        None,
        w.clone(),
        &ats(&[
            "2100-12-31T09:00:00Z",
            "2100-12-31T10:00:00Z",
            "2100-12-31T12:00:00Z",
        ]),
    );
    // A year list cannot name 2101, so this one stops matching.
    let spec = RefSpec {
        excludes: vec![RefCalendar {
            year: one(2100),
            ..daily()
        }],
        ..every(3600, 0)
    };
    check(
        &spec,
        AUCKLAND,
        None,
        w,
        &ats(&[
            "2100-12-31T09:00:00Z",
            "2100-12-31T10:00:00Z",
            "2100-12-31T11:00:00Z",
            "2100-12-31T12:00:00Z",
        ]),
    );
}

#[test]
fn exclusions_and_union() {
    // Three sources give 09:00, and it appears once.
    let union = RefSpec {
        calendars: vec![
            daily_at(9, 0),
            RefCalendar {
                hour: vec![rg(9, 10, 1)],
                ..daily()
            },
        ],
        intervals: vec![(86_400, 32_400)],
        ..RefSpec::default()
    };
    let w = win("2025-01-01T00:00:00Z", "2025-01-02T00:00:00Z");
    check(
        &union,
        None,
        None,
        w.clone(),
        &ats(&["2025-01-01T09:00:00Z", "2025-01-01T10:00:00Z"]),
    );
    // An exclusion removes calendar and interval hits alike.
    let spec = RefSpec {
        excludes: vec![daily_at(9, 0)],
        ..union
    };
    check(&spec, None, None, w, &ats(&["2025-01-01T10:00:00Z"]));
}

#[test]
fn new_york_gap_and_overlap() {
    // 2025-03-09 has no 02:30. EST is -5 and EDT is -4.
    check(
        &cal(daily_at(2, 30)),
        NY,
        None,
        win("2025-03-08T00:00:00Z", "2025-03-11T00:00:00Z"),
        &ats(&["2025-03-08T07:30:00Z", "2025-03-10T06:30:00Z"]),
    );
    // 2025-11-02 has two of 01:30.
    check(
        &cal(daily_at(1, 30)),
        NY,
        None,
        win("2025-11-02T00:00:00Z", "2025-11-03T00:00:00Z"),
        &ats(&["2025-11-02T05:30:00Z", "2025-11-02T06:30:00Z"]),
    );
}

#[test]
fn lord_howe_transitions_agree_with_jiff() {
    // +11 to +10:30 on 6 April 2025 at 02:00 local (15:00Z the day before),
    // and back on 5 October at 02:00 local (15:30Z the day before).
    let z = RefZone::load(
        LORD_HOWE,
        at("2025-01-01T00:00:00Z"),
        at("2026-01-01T00:00:00Z"),
    );
    assert_eq!(
        z.transitions(at("2025-01-01T00:00:00Z"), at("2026-01-01T00:00:00Z")),
        [
            (at("2025-04-05T15:00:00Z"), 39_600, 37_800),
            (at("2025-10-04T15:30:00Z"), 37_800, 39_600),
        ]
    );
}

#[test]
fn lord_howe_half_hour() {
    // 01:45 occurs twice on 6 April: at +11 and at +10:30.
    check(
        &cal(daily_at(1, 45)),
        LORD_HOWE,
        None,
        win("2025-04-05T00:00:00Z", "2025-04-06T00:00:00Z"),
        &ats(&["2025-04-05T14:45:00Z", "2025-04-05T15:15:00Z"]),
    );
    // 02:15 does not exist on 5 October; 02:45 does, at +11.
    let w = win("2025-10-04T00:00:00Z", "2025-10-05T00:00:00Z");
    check(&cal(daily_at(2, 15)), LORD_HOWE, None, w.clone(), &[]);
    check(
        &cal(daily_at(2, 45)),
        LORD_HOWE,
        None,
        w,
        &ats(&["2025-10-04T15:45:00Z"]),
    );
}

#[test]
fn apia_skipped_day() {
    // At 10:00Z on 30 December 2011 Apia moved from -10 to +14 and skipped
    // local 30 December.
    let w = win("2011-12-29T12:00:00Z", "2011-12-31T00:00:00Z");
    let want = ats(&["2011-12-29T22:00:00Z", "2011-12-30T22:00:00Z"]);
    check(&cal(daily_at(12, 0)), APIA, None, w.clone(), &want);
    // The shifted noon of the 30th is the noon of the 31st.
    check(
        &cal(daily_at(12, 0)),
        APIA,
        Some((RefGap::ShiftForward, RefOverlap::Both)),
        w,
        &want,
    );
}

#[test]
fn explicit_gap_policies() {
    let w = win("2025-03-09T00:00:00Z", "2025-03-10T00:00:00Z");
    for (gap, want) in [
        (RefGap::Skip, &[][..]),
        (RefGap::ShiftForward, &["2025-03-09T07:30:00Z"]),
        (RefGap::ShiftBackward, &["2025-03-09T06:30:00Z"]),
        (RefGap::Transition, &["2025-03-09T07:00:00Z"]),
    ] {
        check(
            &cal(daily_at(2, 30)),
            NY,
            Some((gap, RefOverlap::Both)),
            w.clone(),
            &ats(want),
        );
    }
}

#[test]
fn explicit_overlap_policies() {
    let w = win("2025-11-02T00:00:00Z", "2025-11-03T00:00:00Z");
    for (overlap, want) in [
        (RefOverlap::Earlier, &["2025-11-02T05:30:00Z"][..]),
        (RefOverlap::Later, &["2025-11-02T06:30:00Z"]),
        (
            RefOverlap::Both,
            &["2025-11-02T05:30:00Z", "2025-11-02T06:30:00Z"],
        ),
        (RefOverlap::Skip, &[]),
    ] {
        check(
            &cal(daily_at(1, 30)),
            NY,
            Some((RefGap::Skip, overlap)),
            w.clone(),
            &ats(want),
        );
    }
}

#[test]
fn explicit_policy_applies_to_exclusions() {
    let spec = RefSpec {
        excludes: vec![daily_at(2, 30)],
        ..every(1800, 0)
    };
    let w = win("2025-03-09T06:30:00Z", "2025-03-09T08:00:00Z");
    // Literally, no instant reads 02:30 that day.
    check(
        &spec,
        NY,
        None,
        w.clone(),
        &ats(&[
            "2025-03-09T06:30:00Z",
            "2025-03-09T07:00:00Z",
            "2025-03-09T07:30:00Z",
        ]),
    );
    // Shifted forward, the excluded label lands on 07:30Z.
    check(
        &spec,
        NY,
        Some((RefGap::ShiftForward, RefOverlap::Both)),
        w.clone(),
        &ats(&["2025-03-09T06:30:00Z", "2025-03-09T07:00:00Z"]),
    );
    // At the transition, it lands on 07:00Z.
    check(
        &spec,
        NY,
        Some((RefGap::Transition, RefOverlap::Both)),
        w,
        &ats(&["2025-03-09T06:30:00Z", "2025-03-09T07:30:00Z"]),
    );
    // An earlier-only exclusion leaves the second copy of a repeated time.
    let spec = RefSpec {
        excludes: vec![daily_at(1, 30)],
        ..every(3600, 1800)
    };
    check(
        &spec,
        NY,
        Some((RefGap::Skip, RefOverlap::Earlier)),
        win("2025-11-02T05:00:00Z", "2025-11-02T07:00:00Z"),
        &ats(&["2025-11-02T06:30:00Z"]),
    );
}

// ------------------------------------------------------------------ rejected labels

const ERRORS: Policy = Some((RefGap::Error, RefOverlap::Error));
const MISSING: Result<bool, RefFault> = Err(RefFault::MissingTime);

fn spec(calendars: &[RefCalendar], excludes: &[RefCalendar]) -> RefSpec {
    RefSpec {
        calendars: calendars.to_vec(),
        excludes: excludes.to_vec(),
        ..RefSpec::default()
    }
}

/// The model of a spec under both errors, in New York, near `w`.
fn asked(spec: &RefSpec, w: &Range<i64>) -> r::Queries {
    r::validate(spec).unwrap();
    r::Queries::new(spec, NY, ERRORS, w.start - 86_400..w.end)
}

/// The spec with its calendars, and with its exclusions, in both orders.
fn both_orders(calendars: &[RefCalendar], excludes: &[RefCalendar]) -> Vec<RefSpec> {
    let turned = |list: &[RefCalendar]| list.iter().rev().cloned().collect::<Vec<_>>();
    vec![
        spec(calendars, excludes),
        spec(&turned(calendars), excludes),
        spec(calendars, &turned(excludes)),
    ]
}

/// "An error wins among the first and an answer among the second. The order in which a
/// spec lists its members does not change the answer." On March 9, 2025 the missing 02:30
/// is 06:30Z or 07:30Z, and 03:00 is 07:00Z.
#[test]
fn a_calendar_that_fails_beside_one_with_the_start() {
    let day = win("2025-03-09T00:00:00Z", "2025-03-10T00:00:00Z");
    let seven = at("2025-03-09T07:00:00Z");
    let [missing, start] = [daily_at(2, 30), daily_at(3, 0)];
    let page = Err(RefFault::MissingTime);
    for spec in both_orders(&[missing.clone(), start.clone()], &[]) {
        let model = asked(&spec, &day);
        assert_eq!(model.matches(seven), MISSING);
        assert_eq!(model.between(day.clone(), None, 9), page);
        assert_eq!(model.overlapping(day.clone(), 0, None, 9), page);
        assert_eq!(
            r::next(&spec, NY, ERRORS, day.start),
            page.clone().map(|_: r::RefPage| None)
        );
    }
    for spec in both_orders(
        std::slice::from_ref(&start),
        &[missing.clone(), start.clone()],
    ) {
        let model = asked(&spec, &day);
        assert_eq!(model.matches(seven), Ok(false));
        assert_eq!(model.between(day.clone(), None, 9), Ok((vec![], None)));
        assert_eq!(
            model.overlapping(day.clone(), 0, None, 9),
            Ok((vec![], None))
        );
    }
    // "If none has it and one fails."
    let model = asked(&spec(&[start], &[missing]), &day);
    assert_eq!(model.matches(seven), MISSING);
    assert_eq!(model.between(day.clone(), None, 9), page);
    // Without a start there no exclusion is asked.
    assert_eq!(model.matches(seven + 60), Ok(false));
}

/// "`matches` at a start of one calendar does not fail for a rejected label of another
/// included calendar whose first projection is that start." "An exclusion calendar is asked
/// alone, so it fails at a start of the spec that is the first projection of its rejected
/// label." 01:30 is 06:30Z.
#[test]
fn a_label_that_projects_first_to_a_start_of_the_spec() {
    let day = win("2025-03-09T00:00:00Z", "2025-03-10T00:00:00Z");
    let half_past_six = at("2025-03-09T06:30:00Z");
    let [start, missing] = [daily_at(1, 30), daily_at(2, 30)];
    for spec in both_orders(&[start.clone(), missing.clone()], &[]) {
        let model = asked(&spec, &day);
        assert_eq!(model.matches(half_past_six), Ok(true));
        assert_eq!(model.matches(half_past_six + 1), MISSING);
        assert_eq!(model.matches(half_past_six - 1), Ok(false));
        assert_eq!(model.matches(half_past_six + 3_600), MISSING);
        assert_eq!(model.matches(half_past_six + 3_601), Ok(false));
    }
    let only = std::slice::from_ref::<RefCalendar>;
    let model = asked(&spec(only(&start), only(&missing)), &day);
    assert_eq!(model.matches(half_past_six), MISSING);
    for spec in both_orders(only(&start), &[missing, start.clone()]) {
        assert_eq!(asked(&spec, &day).matches(half_past_six), Ok(false));
    }
}

/// The cases of `set_cases.rs` with one Temporal plan, in every order of its calendars
/// and of its exclusions. The model reads no other member. `set_models.rs` lists these
/// cases too, as those that the models of plans and series cannot run.
#[test]
fn sets_with_a_member_that_fails() {
    use set_cases::{Ask, Expect, Fault, Input, Member};
    let instant = |text: &str| {
        let time = chrono::NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ");
        time.unwrap().and_utc().timestamp()
    };
    let calendars = |list: &[set_cases::Daily]| -> Vec<RefCalendar> {
        let own = |&(hour, minute): &(u32, u32)| daily_at(hour as i32, minute as i32);
        list.iter().map(own).collect()
    };
    let fault = |fault| match fault {
        Fault::MissingTime => RefFault::MissingTime,
        Fault::RepeatedTime => RefFault::RepeatedTime,
        Fault::OutOfRange => RefFault::OutOfRange,
        other => unreachable!("{other:?}"),
    };
    let mut ran = vec![];
    for case in set_cases::ALL.concat() {
        for order in set_cases::orders(case.members) {
            let [Member {
                included: true,
                input: Input::Spec(zone, set_cases::Policy::Strict, included, excluded),
            }] = order[..]
            else {
                assert!(
                    !order.iter().any(|m| matches!(m.input, Input::Spec(..))),
                    "{}: a Temporal plan that this test does not run",
                    case.name
                );
                continue;
            };
            assert_eq!(case.work, set_cases::AMPLE, "{}", case.name);
            let spec = spec(&calendars(included), &calendars(excluded));
            r::validate(&spec).unwrap();
            let near = |w: &Range<i64>| {
                r::Queries::new(&spec, Some(zone), ERRORS, w.start - 86_400..w.end)
            };
            match (case.ask, case.expect) {
                (Ask::Matches(at), expect) => {
                    let at = instant(at);
                    let want = match expect {
                        Expect::Is(is) => Ok(is),
                        Expect::Fails(of) => Err(fault(of)),
                        other => unreachable!("{other:?}"),
                    };
                    let got = near(&(at..at + 1)).matches(at);
                    assert_eq!(got, want, "{}: {order:?}", case.name);
                }
                (Ask::Between(from, to, size, cursor), expect) => {
                    let window = instant(from)..instant(to);
                    let want = match expect {
                        Expect::Starts(starts, more) => {
                            let starts = starts.iter().map(|text| instant(text));
                            Ok((starts.collect(), more.map(instant)))
                        }
                        Expect::Fails(of) => Err(fault(of)),
                        other => unreachable!("{other:?}"),
                    };
                    let got = near(&window).between(window, cursor.map(instant), size);
                    assert_eq!(got, want, "{}: {order:?}", case.name);
                }
                (ask, _) => unreachable!("no case asks {ask:?}"),
            }
            if ran.last() != Some(&case.name) {
                ran.push(case.name);
            }
        }
    }
    let listed = [
        "spec-calendar-fails-beside-a-start",
        "spec-label-at-the-start-of-another-calendar",
        "spec-exclusion-label-at-a-start-of-the-spec",
        "spec-exclusion-label-beside-an-excluded-start",
        "spec-exclusion-beside-a-failure",
        "spec-exclusion-fails",
        "spec-page-with-an-excluded-start",
        "spec-page-with-a-failing-calendar",
    ];
    assert_eq!(ran, listed);
}

/// "A page of the overlap query does not fail for a label after its lookahead, although the
/// calendar of that label has no earlier start." "`next`, `between` and `resume` can read a
/// calendar beyond the start that they return or their lookahead, and fail for a label
/// there."
#[test]
fn a_label_after_the_lookahead() {
    let w = win("2025-03-09T04:30:00Z", "2025-03-09T12:00:00Z");
    let [five, six] = ["2025-03-09T05:00:00Z", "2025-03-09T06:00:00Z"].map(at);
    for spec in both_orders(&[daily_at(0, 0), daily_at(1, 0), daily_at(2, 30)], &[]) {
        let model = asked(&spec, &w);
        assert_eq!(
            model.overlapping(w.clone(), 0, None, 1),
            Ok((vec![five], Some(five)))
        );
        assert_eq!(
            model.overlapping(w.clone(), 0, None, 2),
            Err(RefFault::MissingTime)
        );
        assert_eq!(
            model.between(w.clone(), None, 1),
            Err(RefFault::MissingTime)
        );
        assert_eq!(
            r::next(&spec, NY, ERRORS, w.start),
            Err(RefFault::MissingTime)
        );
        // The next start of 02:30 is that of March 10.
        let late = at("2025-03-09T07:30:00Z");
        let tenth = at("2025-03-10T04:00:00Z");
        assert_eq!(r::next(&spec, NY, ERRORS, late), Ok(Some(tenth)));
    }
    // One calendar with the three labels has the start and the lookahead of its own.
    let mut one = daily_at(1, 30);
    one.hour = vec![rg(0, 2, 1)];
    let spec = cal(one);
    let [first, second] = [five + 1_800, six + 1_800];
    let model = asked(&spec, &w);
    assert_eq!(
        model.between(w.clone(), None, 1),
        Ok((vec![first], Some(first)))
    );
    // A label that projects first to a start in the last second fails both queries, since a
    // spec is a plan and not a set.
    let last = w.start..second + 1;
    assert_eq!(
        model.between(last.clone(), None, 9),
        Err(RefFault::MissingTime)
    );
    assert_eq!(
        model.overlapping(last, 0, None, 9),
        Err(RefFault::MissingTime)
    );
}

/// "A spec is still one plan with one length, not a set." "After a start in the last second
/// before b nothing is searched. A rejected label whose first projection is that start then
/// fails a plan, and does not fail a set in which the same member has the start." A label
/// fails an overlap query "exactly when it would fail a `between` query for starts, with no
/// item limit", so the two agree at length 0.
#[test]
fn a_label_that_projects_first_to_a_start_in_the_last_second() {
    let ask = |spec: &RefSpec, zone, w: Range<i64>, after, items| {
        r::validate(spec).unwrap();
        let model = r::Queries::new(spec, zone, ERRORS, w.start - 86_400..w.end);
        let page = model.between(w.clone(), after, items);
        let spans = model.overlapping(w.clone(), 0, after, items);
        assert_eq!(page, spans, "{w:?} after {after:?}, {items} items");
        page
    };
    let missing = Err(RefFault::MissingTime);

    // Apia went from -10:00 to +14:00 at 2011-12-30T10:00Z, the midnight that began
    // December 30, so that day has no labels. Its 23:00 is 09:00Z on December 30 by the
    // offset after the change, and 09:00Z on December 31 by the one before. 23:00 on
    // December 29, at -10:00, is 09:00Z on December 30 too: the only start there.
    let nine = at("2011-12-30T09:00:00Z");
    let apia = cal(daily_at(23, 0));
    assert_eq!(ask(&apia, APIA, nine..nine + 1, None, 9), missing);
    assert_eq!(ask(&apia, APIA, nine..nine + 1, None, 1), missing);
    assert_eq!(ask(&apia, APIA, nine..nine + 2, None, 9), missing);
    // The window before that start holds neither the start nor a projection.
    assert_eq!(
        ask(&apia, APIA, nine - 1..nine, None, 9),
        Ok((vec![], None))
    );
    // After the start as a cursor nothing is left of the window.
    let resumed = ask(&apia, APIA, nine..nine + 1, Some(nine), 9);
    assert_eq!(resumed, Ok((vec![], None)));
    // The same start in the last second of the bounds of the spec.
    let mut bounded = apia;
    bounded.end = Some(nine);
    assert_eq!(ask(&bounded, APIA, nine..nine + 3_600, None, 9), missing);

    // New York repeats 01:30 on November 2, 2025, at 05:30Z and at 06:30Z. No other label
    // is 05:30Z, so the start there is that of an interval.
    let first = at("2025-11-02T05:30:00Z");
    let mut repeated = every(3_600, 1_800);
    repeated.calendars.push(daily_at(1, 30));
    let fails = Err(RefFault::RepeatedTime);
    assert_eq!(ask(&repeated, NY, first..first + 1, None, 9), fails);
    repeated.end = Some(first);
    assert_eq!(ask(&repeated, NY, first..first + 3_600, None, 9), fails);

    // 01:30 on March 9, 2025 is 06:30Z, and the missing 02:30 is 06:30Z or 07:30Z. As the
    // lookahead 06:30Z ends the page before the label. As an item it does not, also on the
    // page after 05:30Z.
    let mut early = daily_at(1, 30);
    early.hour = vec![rg(0, 2, 1)];
    let [five, six] = ["2025-03-09T05:30:00Z", "2025-03-09T06:30:00Z"].map(at);
    let w = five..six + 1;
    let page = ask(&cal(early.clone()), NY, w.clone(), None, 1);
    assert_eq!(page, Ok((vec![five], Some(five))));
    assert_eq!(ask(&cal(early.clone()), NY, w.clone(), None, 2), missing);
    assert_eq!(ask(&cal(early), NY, w, Some(five), 1), missing);
}

/// "If `next` returns no start, its cutoff is the end of the bounds, also after an excluded
/// start in their last second." The label is the 23:00 of the day that Apia left out,
/// 2011-12-30T09:00Z or 2011-12-31T09:00Z. 23:00 on December 29 is 2011-12-30T09:00Z too.
#[test]
fn next_after_an_excluded_start_in_the_last_second() {
    use std::slice::from_ref;
    let nine = at("2011-12-30T09:00:00Z");
    let on = |month, day, c: RefCalendar| RefCalendar {
        month: one(month),
        day_of_month: one(day),
        ..c
    };
    let missing = Err(RefFault::MissingTime);
    let next = |calendar: &RefCalendar, exclude: &RefCalendar, policy, end, after| {
        let mut spec = spec(from_ref(calendar), from_ref(exclude));
        spec.end = Some(end);
        r::validate(&spec).unwrap();
        r::next(&spec, APIA, policy, after)
    };
    let daily = daily_at(23, 0);
    let excluded = on(12, 29, daily.clone());

    // The end of the bounds is the cutoff, and the label projects first before it.
    assert_eq!(next(&daily, &excluded, ERRORS, nine, nine - 1), missing);
    // "`between` and `resume` fail, as the overlap query does."
    let mut bounded = spec(from_ref(&daily), from_ref(&excluded));
    bounded.end = Some(nine);
    let model = r::Queries::new(&bounded, APIA, ERRORS, nine - 86_400..nine + 86_400);
    let window = nine - 1..nine + 3_600;
    let page = Err(RefFault::MissingTime);
    assert_eq!(model.between(window.clone(), None, 9), page);
    assert_eq!(model.overlapping(window, 0, None, 9), page);

    // With bounds that end one second later the search goes on after the excluded start.
    assert_eq!(next(&daily, &excluded, ERRORS, nine + 1, nine - 1), missing);
    // So it does where the start is one second earlier: 22:59:59 is 08:59:59Z.
    let mut early = daily_at(22, 59);
    early.second = one(59);
    let its_start = on(12, 29, early.clone());
    assert_eq!(next(&early, &its_start, ERRORS, nine, nine - 2), missing);

    // "If the whole span lies after `upper`, the label fails no query."
    let before = next(&daily, &excluded, ERRORS, nine - 1, nine - 2);
    assert_eq!(before, Ok(None));
    // "A query from a lower bound at or after the end of its window searches nothing and
    // fails on nothing."
    assert_eq!(next(&daily, &excluded, ERRORS, nine, nine), Ok(None));
    // A gap policy of Skip rejects no missing label, and gives it no start.
    for policy in [None, Some((RefGap::Skip, RefOverlap::Error))] {
        assert_eq!(next(&daily, &excluded, policy, nine, nine - 1), Ok(None));
    }

    // A start that is returned is the cutoff, and the label does not project before it. The
    // excluded one is that of December 28.
    let day_before = on(12, 28, daily.clone());
    let after = nine - 86_400 - 1;
    let found = next(&daily, &day_before, ERRORS, nine, after);
    assert_eq!(found, Ok(Some(nine)));
}

/// The same sentence with a label that is repeated. New York has 01:30 on November 2, 2025
/// at 05:30Z and at 06:30Z, and 00:30 at 04:30Z.
///
/// An excluded start at 05:30Z itself needs an exclusion that has it, and the only label
/// that it could have there is the rejected 01:30. So its own fault comes first.
#[test]
fn next_before_a_repeated_label_in_the_last_second() {
    let first = at("2025-11-02T05:30:00Z");
    let next = |mut spec: RefSpec, end, after| {
        spec.end = Some(end);
        r::validate(&spec).unwrap();
        r::next(&spec, NY, ERRORS, after)
    };
    let repeated = Err(RefFault::RepeatedTime);
    // The excluded start is 04:30Z. The label is before the cutoff only if the bounds have
    // the second 05:30:00Z.
    let mut both = daily_at(0, 30);
    both.hour = vec![rg(0, 1, 1)];
    let midnight = spec(&[both], &[daily_at(0, 30)]);
    let after = first - 3_601;
    assert_eq!(next(midnight.clone(), first, after), repeated);
    assert_eq!(next(midnight, first - 1, after), Ok(None));
    // "An exclusion calendar is asked alone, so it fails at a start of the spec that is the
    // first projection of its rejected label."
    let mut interval = every(3_600, 1_800);
    interval.excludes.push(daily_at(1, 30));
    assert_eq!(next(interval, first, first - 1), repeated);
}

/// "If the page meets several rejected labels, the one with the earliest first projection
/// gives the fault, as for every plan, whatever its kind", and otherwise "the order of a
/// set". November 2, 2025 repeats 01:30, and March 8, 2026 has no 02:30.
#[test]
fn the_fault_of_several_calendars() {
    let on = |month, day, c: RefCalendar| RefCalendar {
        month: one(month),
        day_of_month: one(day),
        ..c
    };
    let calendars = [on(11, 2, daily_at(1, 30)), on(3, 8, daily_at(2, 30))];
    let w = win("2025-10-01T00:00:00Z", "2026-04-01T00:00:00Z");
    for spec in both_orders(&calendars, &[]) {
        let model = asked(&spec, &w);
        let repeated = Err(RefFault::RepeatedTime);
        assert_eq!(model.overlapping(w.clone(), 0, None, 9), repeated);
        assert_eq!(
            model.between(w.clone(), None, 9),
            Err(RefFault::MissingTime)
        );
        assert_eq!(
            r::next(&spec, NY, ERRORS, w.start),
            Err(RefFault::MissingTime)
        );
        assert_eq!(
            model.matches(at("2025-11-02T06:00:00Z")),
            Err(RefFault::RepeatedTime)
        );
    }
}

/// "An occurrence in progress at a starts at a - N + 1 or later", and a label that ends
/// before that fails nothing.
#[test]
fn a_length_reaches_a_label_before_the_window() {
    let mut spec = every(1_800, 0);
    spec.calendars.push(daily_at(2, 30));
    let w = win("2025-03-09T08:00:00Z", "2025-03-09T08:30:00Z");
    let model = asked(&spec, &w);
    assert_eq!(
        model.overlapping(w.clone(), 1_800, None, 9),
        Ok((vec![w.start], None))
    );
    assert_eq!(
        model.overlapping(w.clone(), 1_801, None, 9),
        Err(RefFault::MissingTime)
    );
}

/// A spec has only starts within its bounds, and as an inclusion no label after the year
/// 2100, so a label beyond them could not change an answer.
#[test]
fn a_rejected_label_outside_the_bounds() {
    let w = win("2025-03-09T00:00:00Z", "2025-03-10T00:00:00Z");
    let ask = |start: Option<&str>, end: Option<&str>| {
        let mut spec = cal(daily_at(2, 30));
        (spec.start, spec.end) = (start.map(at), end.map(at));
        asked(&spec, &w).between(w.clone(), None, 9)
    };
    let missing = Err(RefFault::MissingTime);
    let none = Ok((vec![], None));
    assert_eq!(ask(None, Some("2025-03-09T06:29:59Z")), none);
    assert_eq!(ask(None, Some("2025-03-09T06:30:00Z")), missing);
    assert_eq!(ask(Some("2025-03-09T07:30:00Z"), None), missing);
    assert_eq!(ask(Some("2025-03-09T07:30:01Z"), None), none);
}

// ------------------------------------------------------------------ zone table

/// The segment table against jiff's own offset lookup, far enough ahead to
/// rely on the rules past the end of the recorded transitions.
#[test]
fn zone_table_agrees_with_jiff_offsets() {
    use jiff::{tz::TimeZone, Timestamp};
    for name in ["America/New_York", "Pacific/Auckland"] {
        let (canon, data) = jiff_tzdb::get(name).unwrap();
        let tz = TimeZone::tzif(canon, data).unwrap();
        let (lo, hi) = (at("2099-01-01T00:00:00Z"), at("2101-01-02T00:00:00Z"));
        let table = RefZone::load(Some(name), lo, hi);
        let steps = table.transitions(lo, hi);
        assert!(steps.len() >= 4, "{name}");
        for (t, before, after) in steps {
            let offset = |s| i64::from(tz.to_offset(Timestamp::from_second(s).unwrap()).seconds());
            assert_eq!((offset(t - 1), offset(t)), (before, after), "{name} {t}");
        }
    }
}

// ------------------------------------------------------------------ enumeration vs membership

/// A zone and the years whose transitions to probe. A range without any
/// transition is probed at its start.
const PROBES: [(&str, i32, i32); 7] = [
    ("America/New_York", 2025, 2026),
    ("Europe/London", 2025, 2026),
    ("Australia/Sydney", 2025, 2026),
    ("Australia/Lord_Howe", 2025, 2026),
    ("Asia/Kolkata", 2025, 2026),
    // Offset changes of the war years, before the epoch.
    ("Asia/Kolkata", 1941, 1946),
    ("Pacific/Apia", 2011, 2012),
];

/// A transition instant and the offset before it.
fn probe(zone: &str, from: i32, to: i32, pick: usize) -> (i64, i64) {
    let jan = |y: i32| at(&format!("{y}-01-01T00:00:00Z"));
    let (lo, hi) = (jan(from), jan(to));
    let mut steps = kit::changes(zone, lo, hi);
    // Only the skipped day for Apia.
    if zone == "Pacific/Apia" {
        steps.retain(|s| s.2 - s.1 == 86_400);
        assert_eq!(steps.len(), 1);
    }
    if steps.is_empty() {
        (lo, 19_800)
    } else {
        let s = steps[pick % steps.len()];
        (s.0, s.1)
    }
}

/// Ranges within `0..=max`, sometimes all of it.
fn field(max: i32) -> impl Strategy<Value = Vec<RefRange>> {
    prop_oneof![
        3 => Just(vec![rg(0, max, 1)]),
        3 => (0..=max, 1..=17).prop_map(move |(s, step)| vec![rg(s, max, step)]),
        2 => prop::collection::vec((0..=max).prop_map(|v| rg(v, 0, 0)), 1..4),
    ]
}

/// A calendar likely to have labels near a wall clock of `hour`.
fn calendar_near(hour: i32) -> impl Strategy<Value = RefCalendar> {
    let hours = prop_oneof![
        2 => Just(vec![rg(0, 23, 1)]),
        3 => prop::collection::vec(-2..=2i32, 1..4)
            .prop_map(move |ds| ds.iter().map(|d| rg((hour + d).rem_euclid(24), 0, 0)).collect()),
    ];
    let second = prop_oneof![
        4 => Just(one(0)),
        1 => (0..=59, 7..=29).prop_map(|(s, step)| vec![rg(s, 59, step)]),
    ];
    // Mostly every day, month, weekday and year.
    let dow = prop_oneof![5 => Just(vec![rg(0, 6, 1)]), 1 => field(6)];
    let dom = prop_oneof![
        5 => Just(vec![rg(1, 31, 1)]),
        1 => (1..=31, 1..=3).prop_map(|(s, step)| vec![rg(s, 31, step)]),
    ];
    (second, field(59), hours, dom, dow).prop_map(
        |(second, minute, hour, day_of_month, day_of_week)| RefCalendar {
            second,
            minute,
            hour,
            day_of_month,
            day_of_week,
            ..daily()
        },
    )
}

#[derive(Debug, Clone)]
struct Case {
    zone: &'static str,
    spec: RefSpec,
    window: Range<i64>,
}

fn case() -> impl Strategy<Value = Case> {
    (0..PROBES.len(), 0..16usize, -5_400..=5_400i64).prop_flat_map(|(z, pick, shift)| {
        let (zone, from, to) = PROBES[z];
        let (t, before) = probe(zone, from, to, pick);
        let hour = ((t + before).rem_euclid(86_400) / 3600) as i32;
        let interval = (60..=7_200i64).prop_flat_map(|every| (Just(every), 0..every));
        let window = t - 3 * 3600 + shift..t + 3 * 3600 + shift;
        let edge = window.clone();
        (
            prop::collection::vec(calendar_near(hour), 0..3),
            prop::collection::vec(interval, 0..2),
            prop::collection::vec(calendar_near(hour), 0..3),
            prop::option::weighted(0.2, edge.clone()),
            prop::option::weighted(0.2, edge),
        )
            .prop_map(move |(calendars, intervals, excludes, start, end)| Case {
                zone,
                spec: RefSpec {
                    calendars,
                    intervals,
                    cron: Vec::new(),
                    excludes,
                    // Some probes are before the default lower bound.
                    start: start.or(Some(-2_000_000_000)),
                    end,
                },
                window: window.clone(),
            })
    })
}

fn policy() -> impl Strategy<Value = (RefGap, RefOverlap)> {
    (
        prop::sample::select(vec![
            RefGap::Skip,
            RefGap::ShiftForward,
            RefGap::ShiftBackward,
            RefGap::Transition,
        ]),
        prop::sample::select(vec![
            RefOverlap::Earlier,
            RefOverlap::Later,
            RefOverlap::Both,
            RefOverlap::Skip,
        ]),
    )
}

/// Every second of the window, asked one at a time.
fn by_membership(c: &Case, policy: Policy, window: Range<i64>) -> Vec<i64> {
    let member = r::Member::new(&c.spec, Some(c.zone), policy, window.clone());
    window.filter(|&t| member.contains(t)).collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 96,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn enumeration_agrees_with_direct_membership(c in case()) {
        prop_assert_eq!(r::validate(&c.spec), Ok(()));
        prop_assert_eq!(
            r::occurrences(&c.spec, Some(c.zone), None, c.window.clone()),
            by_membership(&c, None, c.window.clone())
        );
    }

    #[test]
    fn enumeration_agrees_with_membership_under_policies(c in case(), p in policy()) {
        // Without the Skip and Both shortcut, each test walks the label table,
        // so keep to the hour either side of the middle of the window.
        let mid = c.window.start + (c.window.end - c.window.start) / 2;
        let window = mid - 3600..mid + 3600;
        prop_assert_eq!(
            r::occurrences(&c.spec, Some(c.zone), Some(p), window.clone()),
            by_membership(&c, Some(p), window)
        );
    }
}

// ------------------------------------------------------------------ validation

#[test]
fn range_validation_per_field() {
    let limits = [
        (0, 59),
        (0, 59),
        (0, 23),
        (1, 31),
        (1, 12),
        (2000, 2100),
        (0, 6),
    ];
    for (i, &(min, max)) in limits.iter().enumerate() {
        let with = |range: RefRange| {
            let mut c = daily();
            let f = match i {
                0 => &mut c.second,
                1 => &mut c.minute,
                2 => &mut c.hour,
                3 => &mut c.day_of_month,
                4 => &mut c.month,
                5 => &mut c.year,
                _ => &mut c.day_of_week,
            };
            *f = vec![range];
            c
        };
        let ok = [
            rg(min, 0, 0),
            rg(max, 0, 0),
            rg(min, max, 1),
            rg(max, max, 1),
            rg(min, max, i32::MAX),
        ];
        let bad = [
            rg(min - 1, 0, 0),
            rg(max + 1, 0, 0),
            rg(min, max + 1, 1),
            rg(min, -1, 1),
            rg(min, max, -1),
        ];
        for range in ok {
            classify(&cal(with(range)), Ok(()));
        }
        for range in bad {
            // The same rules hold for inclusions and exclusions.
            let excluded = RefSpec {
                excludes: vec![with(range)],
                ..RefSpec::default()
            };
            for spec in [cal(with(range)), excluded] {
                classify(&spec, Err(RefError::Invalid));
            }
        }
        // A non-zero end below the start.
        let range = rg(min + 2, min + 1, 1);
        classify(&cal(with(range)), Err(RefError::Invalid));
    }
}

#[test]
fn comment_limit_is_in_bytes() {
    let with = |comment: String| cal(RefCalendar { comment, ..daily() });
    classify(&with("x".repeat(200)), Ok(()));
    classify(&with("x".repeat(201)), Err(RefError::Invalid));
    classify(&with("é".repeat(100)), Ok(()));
    classify(&with("é".repeat(101)), Err(RefError::Invalid));
}

#[test]
fn count_limits() {
    let ranges = |n| {
        cal(RefCalendar {
            second: vec![rg(0, 0, 0); n],
            ..daily()
        })
    };
    classify(&ranges(1024), Ok(()));
    classify(&ranges(1025), Err(RefError::InputLimit));
    for which in 0..3 {
        let spec = |n| {
            let mut s = RefSpec::default();
            match which {
                0 => s.calendars = vec![daily(); n],
                1 => s.intervals = vec![(1, 0); n],
                _ => s.excludes = vec![daily(); n],
            }
            s
        };
        classify(&spec(1024), Ok(()));
        classify(&spec(1025), Err(RefError::InputLimit));
    }
    // Each list has its own limit.
    let spec = RefSpec {
        calendars: vec![daily(); 1024],
        intervals: vec![(1, 0); 1024],
        excludes: vec![daily(); 1024],
        ..RefSpec::default()
    };
    classify(&spec, Ok(()));
}

#[test]
fn interval_validation() {
    for ok in [(1, 0), (60, 59)] {
        classify(&every(ok.0, ok.1), Ok(()));
    }
    // A period longer than Occura's time axis is `OutOfRange` there, as the
    // document says. The model has no such limit.
    let long = (i64::MAX, i64::MAX - 1);
    assert_eq!(r::validate(&every(long.0, long.1)), Ok(()));
    if !model_only() {
        assert_eq!(
            production_spec(&every(long.0, long.1)),
            Err(Error::OutOfRange)
        );
    }
    for bad in [(0, 0), (60, 60)] {
        classify(&every(bad.0, bad.1), Err(RefError::Invalid));
    }
    // Model only: Occura's periods and phases are unsigned.
    for bad in [(-1, 0), (60, -1)] {
        assert_eq!(
            r::validate(&every(bad.0, bad.1)),
            Err(RefError::Invalid),
            "{bad:?}"
        );
    }
}

/// An input with both a fault and an excess count. The document does not rank
/// the two. The model reports any count limit first; Occura's builders report
/// whichever the caller reaches first.
#[test]
fn mixed_faults_differ_in_precedence() {
    let bad_second = RefCalendar {
        second: one(60),
        ..daily()
    };
    let too_many_minutes = RefCalendar {
        minute: vec![rg(0, 0, 0); 1025],
        ..bad_second.clone()
    };
    let mut too_many_calendars = vec![daily(); 1025];
    too_many_calendars[0] = bad_second;
    for spec in [
        cal(too_many_minutes),
        RefSpec {
            calendars: too_many_calendars,
            ..RefSpec::default()
        },
    ] {
        assert_eq!(r::validate(&spec), Err(RefError::InputLimit));
        if !model_only() {
            assert!(matches!(production_spec(&spec), Err(Error::Invalid(_))));
        }
    }
}

// ------------------------------------------------------------------ production comparison goes below

// `faults` is a file beside this one.
#[path = "."]
mod props {
    use super::*;
    use chrono::{Datelike, Timelike};
    use kit::Stop;
    use proptest::strategy::Union;
    use proptest::test_runner::{Config, TestRunner};

    const DAY: i64 = 86_400;
    /// Occurrences beyond this many are cut off the end of a window.
    const MOST: usize = 1_500;

    fn config(default_cases: u32) -> ProptestConfig {
        kit::config(default_cases, 0x0CC0_2026_1221)
    }

    // ---------------------------------------------------------- generators

    /// None is UTC.
    const ZONES: [Option<&str>; 8] = [
        None,
        Some("America/New_York"),
        Some("Europe/London"),
        Some("Australia/Sydney"),
        Some("Australia/Lord_Howe"),
        Some("Pacific/Apia"),
        Some("America/Sao_Paulo"),
        Some("Asia/Kolkata"),
    ];

    /// The wall clock that generated fields are drawn towards.
    #[derive(Clone, Copy, Debug)]
    struct Near {
        year: i32,
        month: i32,
        day: i32,
        hour: i32,
        weekday: i32,
    }

    impl Near {
        fn new(label: i64) -> Near {
            let t = chrono::DateTime::from_timestamp(label, 0)
                .unwrap()
                .naive_utc();
            Near {
                year: t.year(),
                month: t.month() as i32,
                day: t.day() as i32,
                hour: t.hour() as i32,
                weekday: t.weekday().num_days_from_sunday() as i32,
            }
        }
    }

    type Field = BoxedStrategy<Vec<RefRange>>;

    fn weighted(parts: Vec<(u32, Field)>) -> Field {
        Union::new_weighted(parts).boxed()
    }

    fn single(min: i32, max: i32) -> Field {
        (min..=max).prop_map(one).boxed()
    }

    fn list(min: i32, max: i32) -> Field {
        prop::collection::vec((min..=max).prop_map(|v| rg(v, 0, 0)), 1..4).boxed()
    }

    fn span(min: i32, max: i32, width: i32) -> Field {
        (min..=max, 0..=width)
            .prop_map(move |(s, w)| vec![rg(s, (s + w).min(max), 1)])
            .boxed()
    }

    fn stepped(min: i32, max: i32, steps: std::ops::RangeInclusive<i32>) -> Field {
        (min..=max, steps)
            .prop_map(move |(s, step)| vec![rg(s, max, step)])
            .boxed()
    }

    /// `end` 0: one value whatever the step, except for a start of 0.
    fn raw(min: i32, max: i32) -> Field {
        (min.max(1)..=max, 0..=9)
            .prop_map(|(s, step)| vec![rg(s, 0, step)])
            .boxed()
    }

    fn all(min: i32, max: i32) -> Field {
        Just(vec![rg(min, max, 1)]).boxed()
    }

    fn year(near: Near) -> Field {
        let clamp = |y: i32| y.clamp(2000, 2100);
        weighted(vec![
            (14, Just(Vec::new()).boxed()),
            (
                2,
                Just(vec![rg(clamp(near.year - 1), clamp(near.year + 1), 0)]).boxed(),
            ),
            (1, Just(one(clamp(near.year))).boxed()),
            (1, stepped(2000, 2100, 1..=4)),
        ])
    }

    /// A calendar. A `wide` one covers many seconds and minutes, which is safe
    /// for exclusions: they add no occurrences.
    fn calendar(near: Near, wide: bool) -> impl Strategy<Value = RefCalendar> {
        let second = weighted(vec![
            (8, Just(one(0)).boxed()),
            (2, single(0, 59)),
            (1, list(0, 59)),
            (1, stepped(0, 59, 20..=59)),
            (1, span(0, 59, 2)),
            (1, raw(0, 59)),
            (
                if wide { 14 } else { 1 },
                if wide { all(0, 59) } else { single(0, 59) },
            ),
        ]);
        let minute = weighted(vec![
            (4, Just(one(0)).boxed()),
            (3, single(0, 59)),
            (2, list(0, 59)),
            (2, stepped(0, 59, 5..=59)),
            (1, span(0, 59, 6)),
            (1, raw(0, 59)),
            (if wide { 12 } else { 1 }, all(0, 59)),
        ]);
        let hour = weighted(vec![
            (4, all(0, 23)),
            (
                5,
                prop::collection::vec(-2..=2i32, 1..4)
                    .prop_map(move |ds| {
                        ds.iter()
                            .map(|d| rg((near.hour + d).rem_euclid(24), 0, 0))
                            .collect()
                    })
                    .boxed(),
            ),
            (1, single(0, 23)),
            (1, list(0, 23)),
            (1, span(0, 23, 8)),
            (1, stepped(0, 23, 1..=7)),
            (1, raw(0, 23)),
        ]);
        let day_of_month = weighted(vec![
            (12, all(1, 31)),
            (2, Just(one(near.day)).boxed()),
            (1, single(1, 31)),
            (1, list(1, 31)),
            (1, span(1, 31, 10)),
            (1, stepped(1, 31, 1..=4)),
            (1, raw(1, 31)),
        ]);
        let month = weighted(vec![
            (14, all(1, 12)),
            (2, Just(one(near.month)).boxed()),
            (1, list(1, 12)),
            (1, span(1, 12, 4)),
            (1, stepped(1, 12, 1..=3)),
            (1, raw(1, 12)),
        ]);
        let day_of_week = weighted(vec![
            (14, all(0, 6)),
            (2, Just(one(near.weekday)).boxed()),
            (1, list(0, 6)),
            (1, span(0, 6, 4)),
            (1, stepped(0, 6, 1..=3)),
            (1, raw(0, 6)),
        ]);
        (
            (second, minute, hour),
            (day_of_month, month, year(near), day_of_week),
            prop::option::weighted(0.04, 0..6usize),
        )
            .prop_map(
                |((second, minute, hour), (day_of_month, month, year, day_of_week), empty)| {
                    let mut c = RefCalendar {
                        second,
                        minute,
                        hour,
                        day_of_month,
                        month,
                        year,
                        day_of_week,
                        comment: String::new(),
                    };
                    match empty {
                        Some(0) => c.second.clear(),
                        Some(1) => c.minute.clear(),
                        Some(2) => c.hour.clear(),
                        Some(3) => c.day_of_month.clear(),
                        Some(4) => c.month.clear(),
                        Some(_) => c.day_of_week.clear(),
                        None => {}
                    }
                    c
                },
            )
    }

    fn interval() -> impl Strategy<Value = (i64, i64)> {
        prop_oneof![
            1 => 1..=120i64,
            4 => 120..=7_200i64,
            2 => 7_200..=DAY,
            2 => DAY..=40 * DAY,
        ]
        .prop_flat_map(|every| (Just(every), prop_oneof![1 => Just(0), 2 => 0..every]))
    }

    /// Where a window goes.
    #[derive(Clone, Copy, Debug)]
    enum Place {
        /// An offset change of the zone in 2001-2037, if it has one.
        Change(usize),
        /// Any time in 2001-2037.
        Away(i64),
        /// The start of 2101 in UTC.
        Horizon,
        Epoch,
    }

    /// The instant a window is placed around, and the offset there.
    fn anchor(zone: Option<&str>, place: Place) -> (i64, i64) {
        let (lo, hi) = (at("2001-01-01T00:00:00Z"), at("2038-01-01T00:00:00Z"));
        let t = match place {
            Place::Horizon => LAST_INSTANT + 1,
            Place::Epoch => 0,
            Place::Away(t) => t,
            Place::Change(pick) => {
                let steps = zone.map_or_else(Vec::new, |name| kit::changes(name, lo, hi));
                // Half of Apia's picks are the skipped day.
                if zone == APIA && pick % 2 == 0 {
                    probe("Pacific/Apia", 2011, 2012, 0).0
                } else if steps.is_empty() {
                    lo + pick as i64 * 1_000_003 % (hi - lo)
                } else {
                    steps[pick % steps.len()].0
                }
            }
        };
        // Just before, so that a change is described by its old clock.
        let offset = zone.map_or(0, |name| kit::offset(name, t - 1));
        (t, offset)
    }

    #[derive(Debug, Clone)]
    struct Case {
        zone: Option<&'static str>,
        spec: RefSpec,
        window: Range<i64>,
        policy: (RefGap, RefOverlap),
        items: usize,
    }

    /// Windows of `days` days, or shorter when a short interval would fill them.
    fn case(days: std::ops::RangeInclusive<i64>) -> impl Strategy<Value = Case> {
        let lo = at("2001-01-01T00:00:00Z");
        let hi = at("2038-01-01T00:00:00Z");
        let place = prop_oneof![
            6 => (0..4_096usize).prop_map(Place::Change),
            1 => (lo..hi).prop_map(Place::Away),
            2 => Just(Place::Horizon),
            2 => Just(Place::Epoch),
        ];
        let length = (days.start() * DAY..=days.end() * DAY, 0.0..1.0f64);
        (0..ZONES.len(), place, length).prop_flat_map(|(z, place, (length, position))| {
            let zone = ZONES[z];
            let (t, offset) = anchor(zone, place);
            let near = Near::new(t + offset);
            let edge = t - length..t + length;
            // Around the epoch, mostly let the spec reach before it.
            let start = if matches!(place, Place::Epoch) {
                prop_oneof![
                    1 => Just(None),
                    2 => Just(Some(t - 10 * DAY)),
                    1 => edge.clone().prop_map(Some),
                ]
                .boxed()
            } else {
                prop::option::weighted(0.2, edge.clone()).boxed()
            };
            let end = prop::option::weighted(0.2, edge);
            (
                prop::collection::vec(calendar(near, false), 0..4),
                prop::collection::vec(interval(), 0..3),
                prop::collection::vec(
                    prop_oneof![calendar(near, false), calendar(near, true)],
                    0..3,
                ),
                start,
                end,
                policy(),
                1..=40usize,
            )
                .prop_map(
                    move |(calendars, intervals, excludes, start, end, policy, items)| {
                        let shortest = intervals.iter().map(|i| i.0).min();
                        let length = shortest.map_or(length, |e| length.min(e * MOST as i64));
                        let from = t - (position * length as f64) as i64;
                        Case {
                            zone,
                            spec: RefSpec {
                                calendars,
                                intervals,
                                cron: Vec::new(),
                                excludes,
                                start,
                                end,
                            },
                            window: from..from + length,
                            policy,
                            items,
                        }
                    },
                )
        })
    }

    /// The model's list under `policy`, cutting `window` short if it is dense.
    fn expected(c: &Case, policy: Policy) -> (Range<i64>, Vec<i64>) {
        let mut want = r::occurrences(&c.spec, c.zone, policy, c.window.clone());
        let mut window = c.window.clone();
        if want.len() > MOST {
            window.end = want[MOST];
            want.truncate(MOST);
        }
        (window, want)
    }

    /// The default policy and the case's explicit one.
    fn both(c: &Case) -> [Policy; 2] {
        [None, Some(c.policy)]
    }

    // ----------------------------------------------------------- checks

    fn check_list(c: &Case) {
        for policy in both(c) {
            let (window, want) = expected(c, policy);
            with_plan(&c.spec, c.zone, policy, |plan| {
                assert_eq!(pages(plan, &window, c.items), want, "{policy:?}");
            });
        }
    }

    fn check_next(c: &Case) {
        for policy in both(c) {
            let (window, want) = expected(c, policy);
            // Exclusions may remove everything after the window, and `next`
            // pays for each candidate on the way to 2101. End such a spec two
            // days after the window.
            let mut spec = c.spec.clone();
            if !spec.excludes.is_empty() {
                let end = window.end + 2 * DAY;
                spec.end = Some(spec.end.map_or(end, |e| e.min(end)));
            }
            with_plan(&spec, c.zone, policy, |plan| {
                let (got, stop) = kit::walk(plan, window.start - 1, window.end, usize::MAX, WORK);
                assert_eq!(got, want, "{policy:?}");
                match stop {
                    Stop::Limit(t) => assert!(
                        r::is_occurrence(&spec, c.zone, policy, t),
                        "{policy:?}: {t} past the window"
                    ),
                    Stop::End => {
                        let rest = window.end..window.end + 2 * DAY;
                        assert!(
                            r::occurrences(&spec, c.zone, policy, rest).is_empty(),
                            "{policy:?}: exhausted too early"
                        );
                    }
                    Stop::Steps => unreachable!("no step limit"),
                }
            });
        }
    }

    fn check_matches(c: &Case, random: &[u32]) {
        for policy in both(c) {
            let (window, want) = expected(c, policy);
            let member = r::Member::new(&c.spec, c.zone, policy, window.clone());
            let changes = c.zone.map_or_else(Vec::new, |name| {
                kit::changes(name, window.start, window.end)
            });
            let length = window.end - window.start;
            let random = random.iter().map(|&x| window.start + i64::from(x) % length);
            let probes = random.chain(kit::edges(&want, &changes));
            let what = format!("{policy:?}");
            with_plan(&c.spec, c.zone, policy, |plan| {
                kit::membership(plan, &window, want.iter().copied(), |_| true, WORK, &what);
                kit::membership(plan, &window, probes, |t| member.contains(t), WORK, &what);
            });
        }
    }

    /// A value that some range of the field selects.
    fn selected(ranges: &[RefRange], pick: u32) -> Option<i32> {
        let r = ranges.get(pick as usize % ranges.len().max(1))?;
        let step = r.step.max(1);
        let count = (r.end.max(r.start) - r.start) / step + 1;
        Some(r.start + (pick / 7 % count as u32) as i32 * step)
    }

    /// A label drawn towards the calendar: each part comes from a selected
    /// value unless its bit in `stray` says to use the random one.
    fn label(c: &RefCalendar, random: i64, picks: [u32; 6], stray: u8) -> i64 {
        let base = chrono::DateTime::from_timestamp(random, 0)
            .unwrap()
            .naive_utc();
        let part = |i: usize, ranges: &[RefRange], other: i32| {
            if stray & (1 << i) != 0 {
                other
            } else {
                selected(ranges, picks[i]).unwrap_or(other)
            }
        };
        let year = part(0, &c.year, base.year());
        let month = part(1, &c.month, base.month() as i32);
        let day = part(2, &c.day_of_month, base.day() as i32);
        let date = chrono::NaiveDate::from_ymd_opt(year, month as u32, day as u32)
            .unwrap_or_else(|| base.date());
        let time = (
            part(3, &c.hour, base.hour() as i32) as u32,
            part(4, &c.minute, base.minute() as i32) as u32,
            part(5, &c.second, base.second() as i32) as u32,
        );
        date.and_hms_opt(time.0, time.1, time.2)
            .unwrap()
            .and_utc()
            .timestamp()
    }

    fn check_local(c: &RefCalendar, labels: &[i64]) {
        let calendar = production_calendar(c).expect("production rejects the calendar");
        for &l in labels {
            let t = chrono::DateTime::from_timestamp(l, 0).unwrap().naive_utc();
            let local = LocalDateTime::new(
                t.year(),
                t.month() as u8,
                t.day() as u8,
                t.hour() as u8,
                t.minute() as u8,
                t.second() as u8,
            )
            .unwrap();
            assert_eq!(
                calendar.matches_local(local),
                r::calendar_matches_local(c, l),
                "{t}"
            );
        }
    }

    fn check_empty(c: &Case, after: &[i64]) {
        let empty = c.spec.calendars.is_empty() && c.spec.intervals.is_empty();
        for policy in both(c) {
            with_plan(&c.spec, c.zone, policy, |plan| {
                for &t in after.iter().chain([&(c.window.start - 1)]) {
                    // Only `KnownEmpty` is at stake, so a small budget will do:
                    // a spec with inclusions may also run out of it.
                    match plan.next(inst(t), 10_000) {
                        Ok(next) => {
                            assert_eq!(next == Next::KnownEmpty, empty, "{policy:?}: after {t}")
                        }
                        Err(e) => {
                            assert_eq!((e, empty), (Error::BudgetExceeded, false), "after {t}")
                        }
                    }
                }
            });
        }
    }

    /// A calendar anywhere in its domain, with labels to try on it.
    fn local_case() -> impl Strategy<Value = (RefCalendar, Vec<i64>)> {
        let lo = at("1999-01-01T00:00:00Z");
        let hi = at("2103-01-01T00:00:00Z");
        let wide = at("0001-01-01T00:00:00Z")..at("9999-12-31T00:00:00Z");
        (lo..hi)
            .prop_flat_map(|t| prop_oneof![calendar(Near::new(t), false), calendar(Near::new(t), true)])
            .prop_flat_map(move |c| {
                let random = prop_oneof![4 => lo..hi, 1 => wide.clone()];
                let labels = prop::collection::vec(
                    (
                        random,
                        any::<[u32; 6]>(),
                        prop_oneof![2 => Just(0u8), 1 => (0..6u8).prop_map(|i| 1 << i), 1 => any::<u8>()],
                    ),
                    1..40,
                );
                (Just(c), labels)
            })
            .prop_map(|(c, parts)| {
                let labels = parts
                    .into_iter()
                    .map(|(random, picks, stray)| label(&c, random, picks, stray))
                    .collect();
                (c, labels)
            })
    }

    /// Instants to ask `next` from, including ones past every domain.
    fn afters() -> impl Strategy<Value = Vec<i64>> {
        prop::collection::vec(
            prop_oneof![
                Just(at("0001-01-01T00:00:00Z")),
                Just(LAST_INSTANT),
                Just(at("9999-12-31T23:59:58Z")),
                at("1960-01-01T00:00:00Z")..at("2110-01-01T00:00:00Z"),
            ],
            0..3,
        )
    }

    // ------------------------------------------------------- properties

    proptest! {
        #![proptest_config(config(160))]

        #[test]
        fn pages_agree(c in case(1..=4)) {
            if !model_only() {
                check_list(&c);
            }
        }

        #[test]
        fn next_chain_agrees(c in case(1..=4)) {
            if !model_only() {
                check_next(&c);
            }
        }

        #[test]
        fn matches_agrees(c in case(1..=4), random in prop::collection::vec(any::<u32>(), 16)) {
            if !model_only() {
                check_matches(&c, &random);
            }
        }
    }

    proptest! {
        #![proptest_config(config(512))]

        #[test]
        fn matches_local_agrees((c, labels) in local_case()) {
            if !model_only() {
                check_local(&c, &labels);
            }
        }

        #[test]
        fn known_empty_without_inclusions(c in case(1..=1), after in afters()) {
            if !model_only() {
                check_empty(&c, &after);
            }
        }
    }

    // -------------------------------------------------------- cron strings

    /// Draws from a list of random words, and zero once they are used up.
    struct Picks<'a>(&'a [u32], usize);

    impl Picks<'_> {
        fn word(&mut self) -> u32 {
            self.1 += 1;
            self.0.get(self.1 - 1).copied().unwrap_or(0)
        }
        fn below(&mut self, n: i32) -> i32 {
            (self.word() % n.max(1) as u32) as i32
        }
        fn between(&mut self, lo: i32, hi: i32) -> i32 {
            lo + self.below(hi - lo + 1)
        }
        fn chance(&mut self, percent: i32) -> bool {
            self.below(100) < percent
        }
    }

    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    const WEEKDAYS: [&str; 7] = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];

    /// A value as digits, sometimes padded or signed, or as a name prefix.
    fn value(p: &mut Picks, v: i32, names: Option<(&[&str], usize, i32)>) -> String {
        if let Some((names, least, first)) = names {
            if v - first < names.len() as i32 && p.chance(40) {
                let name = names[(v - first) as usize];
                let n = p.between(least as i32, name.len() as i32) as usize;
                return match p.below(3) {
                    0 => name[..n].to_uppercase(),
                    1 => name[..1].to_uppercase() + &name[1..n],
                    _ => name[..n].to_string(),
                };
            }
        }
        match p.below(12) {
            0 => format!("0{v}"),
            1 => format!("+{v}"),
            _ => v.to_string(),
        }
    }

    /// One item whose values are drawn towards `near`.
    fn item(
        p: &mut Picks,
        lo: i32,
        hi: i32,
        near: i32,
        names: Option<(&[&str], usize, i32)>,
    ) -> String {
        let a = if p.chance(60) {
            (near + p.between(-1, 1)).clamp(lo, hi)
        } else {
            p.between(lo, hi)
        };
        let b = p.between(a, hi);
        let step = match p.below(4) {
            0 => p.between(1, 3).to_string(),
            1 => p.between(1, hi - lo + 2).to_string(),
            2 => "+2".to_string(),
            _ => ["4294967296", "2147483648", "9223372036854775807"][p.below(3) as usize].into(),
        };
        match p.below(12) {
            0..=4 => value(p, a, names),
            5 | 6 => format!("{}-{}", value(p, a, names), value(p, b, names)),
            7 => format!("*/{step}"),
            8 => format!("{}/{step}", value(p, a, names)),
            9 => format!("{}-{}/{step}", value(p, a, names), value(p, b, names)),
            _ => "*".to_string(),
        }
    }

    /// A field: `*` with probability `star` percent, else one to three items.
    fn field_text(
        p: &mut Picks,
        star: i32,
        (lo, hi): (i32, i32),
        near: i32,
        names: Option<(&[&str], usize, i32)>,
    ) -> String {
        if p.chance(star) {
            return "*".to_string();
        }
        let count = 1 + p.below(3) * p.below(2);
        let items: Vec<String> = (0..count).map(|_| item(p, lo, hi, near, names)).collect();
        items.join(",")
    }

    fn duration(p: &mut Picks, seconds: i64) -> String {
        let (d, h, m, s) = (
            seconds / DAY,
            seconds / 3600 % 24,
            seconds / 60 % 60,
            seconds % 60,
        );
        let mut text = String::new();
        match p.below(4) {
            0 => text = format!("{seconds}s"),
            1 => text = format!("{}m{}s", seconds / 60, s),
            _ => {
                for (v, unit) in [(d, "d"), (h, "h"), (m, "m"), (s, "s")] {
                    if v > 0 {
                        text += &format!("{v}{unit}");
                    }
                }
            }
        }
        if text.is_empty() {
            text = "0s".into();
        }
        if p.chance(25) {
            let unit = ["ms", "us", "\u{b5}s", "\u{3bc}s", "ns"][p.below(5) as usize];
            text += &format!("{}{unit}", p.between(1, 999));
        }
        text
    }

    /// A cron string that the profile accepts, drawn towards `near`.
    fn cron_text(p: &mut Picks, near: Near) -> String {
        let body = match p.below(20) {
            0 | 1 => [
                "@yearly",
                "@annually",
                "@monthly",
                "@weekly",
                "@daily",
                "@midnight",
                "@hourly",
            ][p.below(7) as usize]
                .to_string(),
            2..=4 => {
                let every = match p.below(4) {
                    0 => i64::from(p.between(1, 120)),
                    1 => i64::from(p.between(120, 7_200)),
                    2 => i64::from(p.between(7_200, DAY as i32)),
                    _ => i64::from(p.between(1, 40)) * DAY,
                };
                let phase = match p.below(4) {
                    0 => String::new(),
                    1 => "/".to_string(),
                    2 => "/0".to_string(),
                    _ => {
                        let phase = i64::from(p.word()) % every;
                        format!("/{}", duration(p, phase))
                    }
                };
                format!("@every {}{phase}", duration(p, every))
            }
            _ => {
                let mut fields = Vec::new();
                let count = [5, 5, 5, 6, 7, 7][p.below(6) as usize];
                if count == 7 {
                    fields.push(field_text(p, 5, (0, 59), 0, None));
                }
                fields.push(field_text(p, 25, (0, 59), 0, None));
                fields.push(field_text(p, 45, (0, 23), near.hour, None));
                fields.push(field_text(p, 75, (1, 31), near.day, None));
                fields.push(field_text(
                    p,
                    80,
                    (1, 12),
                    near.month,
                    Some((&MONTHS, 3, 1)),
                ));
                // Weekday 7, and the full week that the server shortens.
                fields.push(match p.below(12) {
                    0 => ["1-7", "1/1", "mon-7", "7", "5-7", "0-7", "7/2", "sa-7"]
                        [p.below(8) as usize]
                        .to_string(),
                    _ => field_text(p, 70, (0, 7), near.weekday, Some((&WEEKDAYS, 2, 0))),
                });
                if count > 5 {
                    let year = near.year.clamp(2000, 2100);
                    fields.push(match p.below(6) {
                        0 => year.to_string(),
                        1 => format!("{}-{}", (year - 1).max(2000), (year + 1).min(2100)),
                        2 => format!("*/{}", p.between(1, 4)),
                        3 => format!("{year},{}", p.between(2000, 2100)),
                        _ => "*".to_string(),
                    });
                }
                let gap = [" ", "  ", "\t", "\u{a0}", " \u{3000}"]
                    [p.below(5) as usize * p.below(2) as usize];
                fields.join(gap)
            }
        };
        let comment = match p.below(6) {
            0 => " # why",
            1 => "#3",
            _ => "",
        };
        let pad = ["", " ", "\t", "\u{2003}"][p.below(4) as usize * p.below(2) as usize];
        format!("{pad}{body}{comment}{pad}")
    }

    /// A case with one to three cron strings beside its other members. In
    /// a zone, the field-form strings sometimes name it with a prefix, and
    /// then no `@every` string is kept.
    fn cron_case(days: std::ops::RangeInclusive<i64>) -> impl Strategy<Value = Case> {
        (
            case(days),
            prop::collection::vec(any::<u32>(), 96),
            1..=3usize,
        )
            .prop_map(|(mut c, words, count)| {
                let offset = c.zone.map_or(0, |name| {
                    let (canon, data) = jiff_tzdb::get(name).unwrap();
                    let tz = jiff::tz::TimeZone::tzif(canon, data).unwrap();
                    let middle = (c.window.start + c.window.end) / 2;
                    i64::from(
                        tz.to_offset(jiff::Timestamp::from_second(middle).unwrap())
                            .seconds(),
                    )
                });
                let near = Near::new((c.window.start + c.window.end) / 2 + offset);
                let mut p = Picks(&words, 0);
                let mut texts: Vec<String> = (0..count).map(|_| cron_text(&mut p, near)).collect();
                if let (Some(zone), true) = (c.zone, p.chance(30)) {
                    texts.retain(|t| !t.contains("@every"));
                    let prefix = if p.chance(50) { "CRON_TZ" } else { "TZ" };
                    for t in &mut texts {
                        *t = format!("{prefix}={zone} {}", t.trim_start());
                    }
                }
                // A short `@every` would fill the window.
                let shortest = texts
                    .iter()
                    .filter_map(|t| match r::parse_cron(t) {
                        Ok(r::RefCron::Every { every, .. }) => Some(every),
                        _ => None,
                    })
                    .min();
                if let Some(every) = shortest {
                    let length = (c.window.end - c.window.start).min(every * MOST as i64);
                    c.window.end = c.window.start + length;
                }
                // Sometimes the cron strings are the only inclusions.
                if p.chance(50) {
                    c.spec.calendars.clear();
                    c.spec.intervals.clear();
                }
                c.spec.cron = texts;
                c
            })
    }

    /// Text near the grammar: an accepted string with a few characters
    /// inserted, removed or replaced.
    fn mutated() -> impl Strategy<Value = String> {
        const ALPHABET: &str =
            "0123456789*,-/#@+.=?LW \tjfmasondJFMASONDeyurtihcbplgvEYURTI\u{130}\u{a0}:_";
        (
            prop::collection::vec(any::<u32>(), 64),
            prop::collection::vec((any::<u32>(), 0..3u8, any::<u32>()), 0..4),
        )
            .prop_map(|(words, edits)| {
                let near = Near::new(i64::from(words[0]));
                let mut p = Picks(&words, 1);
                let mut text: Vec<char> = cron_text(&mut p, near).chars().collect();
                if p.chance(15) {
                    let name = ["Europe/London", "UTC", ""][p.below(3) as usize];
                    let prefix: String = format!("CRON_TZ={name} ");
                    text.splice(0..0, prefix.chars());
                }
                let alphabet: Vec<char> = ALPHABET.chars().collect();
                for (place, kind, pick) in edits {
                    let i = place as usize % (text.len() + 1);
                    let c = alphabet[pick as usize % alphabet.len()];
                    match kind {
                        0 => text.insert(i, c),
                        1 if i < text.len() => {
                            text.remove(i);
                        }
                        _ if i < text.len() => text[i] = c,
                        _ => {}
                    }
                }
                text.into_iter().collect()
            })
    }

    /// The model and Occura must read a string alike: the same class and,
    /// when it is accepted, the same zone, comment, interval and labels.
    fn check_text(text: &str, labels: &[i64]) {
        use occura::recurrence::temporal::CronString;
        let want = r::parse_cron(text);
        let got = CronString::parse(text).map_err(production::class);
        let (want, got) = match (want, got) {
            (Err(want), Err(got)) => return assert_eq!(got, want, "{text:?}"),
            (Ok(want), Ok(got)) => (want, got),
            (want, got) => panic!("{text:?}: model {want:?}, occura {got:?}"),
        };
        assert_eq!(got.source(), text);
        match &want {
            r::RefCron::Every {
                every,
                phase,
                comment,
            } => {
                let i = got.interval().expect("an interval");
                assert_eq!(
                    (i.every() as i64, i.phase() as i64),
                    (*every, *phase),
                    "{text:?}"
                );
                assert_eq!(got.comment(), comment, "{text:?}");
                assert_eq!(got.zone_name(), None, "{text:?}");
            }
            r::RefCron::Fields { zone, comment, .. } => {
                assert_eq!(got.zone_name(), zone.as_deref(), "{text:?}");
                assert_eq!(got.comment(), comment, "{text:?}");
                let cron = got.cron().expect("fields");
                for &l in labels {
                    let t = chrono::DateTime::from_timestamp(l, 0).unwrap().naive_utc();
                    let label = LocalDateTime::new(
                        t.year(),
                        t.month() as u8,
                        t.day() as u8,
                        t.hour() as u8,
                        t.minute() as u8,
                        t.second() as u8,
                    )
                    .unwrap();
                    assert_eq!(
                        cron.matches_local(label),
                        r::cron_matches_local(&want, l),
                        "{text:?} at {t}"
                    );
                }
            }
        }
    }

    /// Labels of 1995 through 2105, half of them on a whole minute.
    fn cron_labels() -> impl Strategy<Value = Vec<i64>> {
        let (lo, hi) = (at("1995-01-01T00:00:00Z"), at("2106-01-01T00:00:00Z"));
        prop::collection::vec((lo..hi, any::<bool>()), 24).prop_map(|v| {
            v.into_iter()
                .map(|(t, whole)| if whole { t - t % 60 } else { t })
                .collect()
        })
    }

    /// A property too slow for one core, with the cases of `proptest!`.
    fn slow<S: Strategy>(
        cases: u32,
        strategy: impl Fn() -> S + Sync,
        check: impl Fn(S::Value) + Sync,
    ) {
        if !model_only() {
            kit::on_every_core(config(cases), file!(), strategy, check);
        }
    }

    fn words(count: usize) -> impl Strategy<Value = Vec<u32>> {
        prop::collection::vec(any::<u32>(), count)
    }

    #[test]
    fn cron_pages_agree() {
        slow(160, || cron_case(1..=4), |c| check_list(&c));
    }

    #[test]
    fn cron_next_chain_agrees() {
        slow(160, || cron_case(1..=4), |c| check_next(&c));
    }

    #[test]
    fn cron_matches_agrees() {
        let strategy = || (cron_case(1..=4), words(16));
        slow(160, strategy, |(c, random)| check_matches(&c, &random));
    }

    /// The threads must check the cases that one thread checks, each once.
    #[test]
    fn every_core_together_checks_the_same_cases() {
        let config = || Config {
            failure_persistence: None,
            ..config(300)
        };
        let strategy = || (cron_case(1..=4), words(16));
        let seen = std::sync::Mutex::new(Vec::new());
        let note = |case| seen.lock().unwrap().push(format!("{case:?}"));
        let sorted = || {
            let mut cases = std::mem::take(&mut *seen.lock().unwrap());
            cases.sort();
            cases
        };
        let mut runner = TestRunner::new(config());
        let one = runner.run(&strategy(), |case| {
            note(case);
            Ok(())
        });
        one.unwrap();
        let one = sorted();
        assert!(one.len() >= config().cases as usize);
        for threads in [1, 2, 7] {
            kit::on_threads(threads, config(), file!(), strategy, note);
            assert!(sorted() == one, "{threads} threads");
        }
    }

    /// A run that a time limit stops must name the case that takes long.
    #[test]
    fn a_slow_case_is_named_while_it_runs() {
        use std::sync::Mutex;
        use std::time::{Duration, Instant as Clock};
        let config = Config {
            failure_persistence: None,
            ..config(40)
        };
        let slow = Duration::from_millis(100);
        let (named, first) = (Mutex::new(Vec::new()), Mutex::new(None));
        let check = |n: u32| {
            if first.lock().unwrap().is_some() {
                return;
            }
            *first.lock().unwrap() = Some(n);
            // Until it is named, for ten seconds at most.
            let start = Clock::now();
            while named.lock().unwrap().is_empty() && start.elapsed() < 100 * slow {
                std::thread::sleep(slow / 10);
            }
        };
        let report = |text: &str| named.lock().unwrap().push(text.to_string());
        kit::on_threads_watched(1, config, file!(), any::<u32>, check, slow, report);
        let n = first.into_inner().unwrap().unwrap();
        let text = format!("{}: still checking after 100ms: case 0: {n}", file!());
        assert_eq!(named.into_inner().unwrap(), [text]);
    }

    /// A failure must stop the test and shrink as far as on one thread.
    #[test]
    fn a_failure_on_any_core_is_shrunk() {
        let fails = |n: u32| assert!(n < 1_000, "too large");
        for threads in [1, 4] {
            let config = Config {
                failure_persistence: None,
                ..config(300)
            };
            let run = || kit::on_threads(threads, config, file!(), any::<u32>, fails);
            let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_err();
            let message = panic.downcast_ref::<String>().unwrap();
            assert!(
                message.contains("minimal failing input: 1000\n"),
                "{message}"
            );
        }
    }

    proptest! {
        #![proptest_config(config(1024))]

        #[test]
        fn cron_text_agrees(text in mutated(), labels in cron_labels()) {
            if !model_only() {
                check_text(&text, &labels);
            }
        }

        #[test]
        fn cron_arbitrary_text_agrees(text in "[0-9*,/# @a-zA-Z+.=\\-\u{130}\t]{0,40}", labels in cron_labels()) {
            if !model_only() {
                check_text(&text, &labels);
            }
        }
    }

    #[path = "temporal_faults.rs"]
    mod faults;

    /// Heavy sweep: more cases and wider windows.
    mod heavy {
        use super::*;

        fn check_all((c, random): (Case, Vec<u32>)) {
            check_list(&c);
            check_next(&c);
            check_matches(&c, &random);
        }

        #[test]
        #[ignore]
        fn wide_window_sweep() {
            slow(2000, || (case(1..=40), words(64)), check_all);
        }

        #[test]
        #[ignore]
        fn cron_wide_window_sweep() {
            slow(2000, || (cron_case(1..=40), words(64)), check_all);
        }
    }
}
