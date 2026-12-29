//! Status codes, dispatch, effort and versions. Expected instants are derived
//! by hand from docs/cron.md and docs/engine.md.
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Limits, Next, Overlap, Policy, Reason, LITERAL_CLOCK,
    PRE_TRANSITION,
};
use occura_host::{open, versions, Detail, Format, NamedPolicy, Page, Status, Stop};
use std::collections::BTreeSet;

const EFFORT: u32 = 100_000;
const NEW_YORK: Option<&str> = Some("America/New_York");
const FRAGMENT: Format = Format::RruleFragment;
const VALUE: Format = Format::RruleValue;

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

/// The status of `open`, or else of `next` after a cursor.
fn status(
    (format, text, start, zone): (Format, &str, Option<&str>, Option<&str>),
    policy: Option<NamedPolicy>,
    after: &str,
    effort: u32,
) -> (Status, Detail) {
    let answer =
        open(format, text, start, zone, policy, None).and_then(|h| h.next(at(after), effort));
    let detail = answer.as_ref().err().map_or(Detail::None, |s| s.detail);
    (Status::of(&answer), detail)
}

#[test]
fn every_status_from_text() {
    let long = " ".repeat(65_537);
    let reject = Some(NamedPolicy::Reject);
    let once = "DTSTART:20250101T000000Z";
    let zero = "DTSTART:20250101T000000Z\nRRULE:FREQ=DAILY;COUNT=0";
    // 2025-01-01 is a Wednesday.
    let monday = "DTSTART:20250101T000000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO";
    let named = "DTSTART;TZID=America/New_York:20250101T000000";
    // Five hours behind UTC, this is 04:59:59Z on the first day of year 10000.
    let last = "DTSTART;TZID=America/New_York:99991231T235959";
    let gap = "DTSTART;TZID=America/New_York:20250309T023000";
    let fold = "DTSTART;TZID=America/New_York:20251102T013000";
    let cases = [
        ((FRAGMENT, once, None, None), None, EFFORT, Status::Ok),
        ((FRAGMENT, "", None, None), None, EFFORT, Status::KnownEmpty),
        // The first three days are over at the cursor.
        (
            (VALUE, "FREQ=DAILY;COUNT=3", Some("20240101T000000Z"), None),
            None,
            EFFORT,
            Status::Exhausted,
        ),
        ((FRAGMENT, zero, None, None), None, EFFORT, Status::Invalid),
        (
            (Format::CronVixie, "@reboot", None, None),
            None,
            EFFORT,
            Status::Unsupported,
        ),
        (
            (FRAGMENT, named, None, None),
            None,
            EFFORT,
            Status::MissingZone,
        ),
        (
            (FRAGMENT, last, None, NEW_YORK),
            None,
            EFFORT,
            Status::OutOfRange,
        ),
        (
            (FRAGMENT, &long, None, None),
            None,
            EFFORT,
            Status::InputLimit,
        ),
        (
            (Format::CronPosix2017, "0 0 * * *", None, None),
            None,
            0,
            Status::BudgetExceeded,
        ),
        (
            (FRAGMENT, monday, None, None),
            None,
            EFFORT,
            Status::Unsynchronized,
        ),
        (
            (FRAGMENT, gap, None, NEW_YORK),
            reject,
            EFFORT,
            Status::MissingTime,
        ),
        (
            (FRAGMENT, fold, None, NEW_YORK),
            reject,
            EFFORT,
            Status::RepeatedTime,
        ),
    ];
    let mut seen = BTreeSet::new();
    for (input, policy, effort, want) in cases {
        let (got, _) = status(input, policy, "20241231T000000Z", effort);
        assert_eq!(got, want, "{input:?}");
        seen.insert(got.code());
    }
    // A single schedule is always attempted.
    let all = Status::ALL.iter().filter(|s| **s != Status::NotAttempted);
    let all: BTreeSet<_> = all.map(|s| s.code()).collect();
    assert_eq!(seen, all);
}

#[test]
fn faults_of_open_carry_their_reason() {
    let daily = "FREQ=DAILY";
    let utc = Some("20250101T000000Z");
    let local = Some("20250101T000000");
    let engine = Detail::Engine;
    let cases = [
        // A start belongs to a bare rule only, which needs one.
        (
            (FRAGMENT, "", utc, None),
            Status::Invalid,
            Detail::UnexpectedStart,
        ),
        (
            (Format::CronVixie, "* * * * *", utc, None),
            Status::Invalid,
            Detail::UnexpectedStart,
        ),
        (
            (VALUE, daily, None, None),
            Status::Invalid,
            engine(Reason::MissingStart),
        ),
        (
            (VALUE, daily, Some("20250101"), NEW_YORK),
            Status::Invalid,
            engine(Reason::DateTimeSyntax),
        ),
        // The zone is absent, unknown, misspelt, different, or not wanted.
        (
            (VALUE, daily, local, None),
            Status::MissingZone,
            Detail::None,
        ),
        (
            (VALUE, daily, local, Some("Mars/Olympus")),
            Status::MissingZone,
            Detail::None,
        ),
        (
            (VALUE, daily, local, Some("america/new_york")),
            Status::MissingZone,
            Detail::None,
        ),
        (
            (VALUE, daily, utc, NEW_YORK),
            Status::MissingZone,
            Detail::None,
        ),
        (
            (
                FRAGMENT,
                "DTSTART;TZID=Europe/London:20250101T000000",
                None,
                NEW_YORK,
            ),
            Status::MissingZone,
            Detail::None,
        ),
        // The text is read before the zone.
        (
            (VALUE, "FREQ=OFTEN", local, Some("Mars/Olympus")),
            Status::Invalid,
            engine(Reason::Frequency),
        ),
        (
            (Format::CronEventBridge, "0 9 * * ? *", None, NEW_YORK),
            Status::Unsupported,
            engine(Reason::CronPolicy),
        ),
        (
            (Format::CronVixie, "@reboot", None, None),
            Status::Unsupported,
            engine(Reason::CronReboot),
        ),
    ];
    for ((format, text, start, zone), status, detail) in cases {
        let stop = open(format, text, start, zone, None, None).unwrap_err();
        assert_eq!(
            (stop.status, stop.detail),
            (status, detail),
            "{text} {start:?} {zone:?}"
        );
    }
    let stop = open(Format::CronVixie, "@reboot", None, None, None, None).unwrap_err();
    assert_eq!(stop.to_string(), "unsupported: @reboot");
    assert_eq!((stop.status.code(), stop.detail.code()), (4, 163));
}

#[test]
fn query_arguments() {
    let handle = open(Format::CronPosix2017, "0 0 * * *", None, None, None, None).unwrap();
    let day = 86_400;
    let code = |r: Result<Page, Stop>| Status::of(&r);
    for bad in [i64::MIN, -62_135_596_801, 253_402_300_800, i64::MAX] {
        assert_eq!(Status::of(&handle.next(bad, EFFORT)), Status::OutOfRange);
        assert_eq!(
            Status::of(&handle.previous(bad, EFFORT)),
            Status::OutOfRange
        );
        assert_eq!(Status::of(&handle.matches(bad, EFFORT)), Status::OutOfRange);
        assert_eq!(
            code(handle.between(bad, bad, 1, EFFORT)),
            Status::OutOfRange
        );
        assert_eq!(
            code(handle.resume(0, day, bad, 1, EFFORT)),
            Status::OutOfRange
        );
    }
    assert_eq!(code(handle.between(day, 0, 1, EFFORT)), Status::Invalid);
    assert_eq!(code(handle.between(0, day, 0, EFFORT)), Status::Invalid);
    assert_eq!(code(handle.between(0, day, 65_536, EFFORT)), Status::Ok);
    assert_eq!(
        code(handle.between(0, day, 65_537, EFFORT)),
        Status::InputLimit
    );
    assert_eq!(code(handle.resume(0, day, 0, 0, EFFORT)), Status::Invalid);
    assert_eq!(code(handle.resume(0, day, 0, 65_536, EFFORT)), Status::Ok);
    assert_eq!(
        code(handle.resume(0, day, 0, 65_537, EFFORT)),
        Status::InputLimit
    );
    assert_eq!(code(handle.resume(0, day, day, 1, EFFORT)), Status::Invalid);
    assert_eq!(handle.next(-1, u32::MAX), Ok(0));
    let empty = Page {
        items: vec![],
        more: None,
    };
    assert_eq!(handle.between(1, 2, 1, EFFORT), Ok(empty));
    // The last second of the domain can be found, but no window holds it.
    // New York is five hours behind UTC in winter.
    let utc = open(FRAGMENT, "DTSTART:99991231T235959Z", None, None, None, None);
    let text = "DTSTART;TZID=America/New_York:99991231T185959";
    let zoned = open(FRAGMENT, text, None, NEW_YORK, None, None);
    for end in [utc.unwrap(), zoned.unwrap()] {
        assert_eq!(end.next(0, EFFORT), Ok(253_402_300_799));
        assert_eq!(end.matches(253_402_300_799, EFFORT), Ok(true));
    }
    // The day of the last midnight that the domain holds.
    let last = at("99991231T000000Z");
    assert_eq!(Status::of(&handle.next(last, EFFORT)), Status::Exhausted);
}

/// Each name must reach its own dialect.
#[test]
fn formats_keep_their_meaning() {
    let next = |format, text, zone, after| {
        open(format, text, None, zone, None, None).and_then(|h| h.next(at(after), EFFORT))
    };
    let new_year = "20250101T000000Z";
    // POSIX: February or any Monday. The others: Mondays in February.
    let text = "0 0 * 2 1";
    for (format, want) in [
        (Format::CronPosix2017, "20250106T000000Z"),
        (Format::CronVixie, "20250203T000000Z"),
        (Format::CronKubernetes, "20250203T000000Z"),
        (Format::CronTemporal, "20250203T000000Z"),
    ] {
        assert_eq!(next(format, text, None, new_year), Ok(at(want)));
    }
    // Vixie: Mondays on odd days, as */2 counts as a star. Kubernetes: any
    // Monday or odd day. POSIX has no steps.
    let text = "0 0 */2 * 1";
    let vixie = next(Format::CronVixie, text, None, new_year);
    assert_eq!(vixie, Ok(at("20250113T000000Z")));
    let kubernetes = next(Format::CronKubernetes, text, None, new_year);
    assert_eq!(kubernetes, Ok(at("20250103T000000Z")));
    assert!(next(Format::CronPosix2017, text, None, new_year).is_err());
    // Temporal needs both day fields: Friday 13 June. Kubernetes takes
    // either: Friday 3 January.
    let text = "0 0 13 * 5";
    let temporal = next(Format::CronTemporal, text, None, new_year);
    assert_eq!(temporal, Ok(at("20250613T000000Z")));
    let kubernetes = next(Format::CronKubernetes, text, None, new_year);
    assert_eq!(kubernetes, Ok(at("20250103T000000Z")));
    // A prefix requires its zone and does not supply it. 09:00 is UTC-5.
    let text = "TZ=America/New_York 0 9 * * *";
    let prefixed = |zone| next(Format::CronTemporal, text, zone, new_year);
    assert_eq!(prefixed(NEW_YORK), Ok(at("20250101T140000Z")));
    assert_eq!(prefixed(None).unwrap_err().status, Status::MissingZone);
    let other = prefixed(Some("Europe/Paris")).unwrap_err();
    assert_eq!(other.status, Status::Invalid);
    // Six fields start with the second in Quartz and end with the year in
    // EventBridge.
    let quartz = next(Format::CronQuartz, "5 10 1 ? * 2", None, new_year);
    assert_eq!(quartz, Ok(at("20250106T011005Z")));
    let bridge = next(Format::CronEventBridge, "5 10 1 * ? 2025", None, new_year);
    assert_eq!(bridge, Ok(at("20250101T100500Z")));

    // Default policies. 02:30 is missing on 2025-03-09, when New York goes
    // from UTC-5 to UTC-4 at 07:00Z. It exists on 2026-03-09, at UTC-4.
    let spring = "20250301T000000Z";
    for (format, text, want) in [
        (Format::CronPosix2017, "30 2 9 3 *", "20250309T073000Z"),
        (Format::CronVixie, "30 2 9 3 *", "20250309T070000Z"),
        (Format::CronKubernetes, "30 2 9 3 *", "20260309T063000Z"),
        (Format::CronTemporal, "30 2 9 3 *", "20260309T063000Z"),
        (Format::CronQuartz, "0 30 2 9 3 ?", "20260309T063000Z"),
    ] {
        assert_eq!(
            next(format, text, NEW_YORK, spring),
            Ok(at(want)),
            "{format:?}"
        );
    }
    // 01:30 occurs at 05:30Z and 06:30Z on 2025-11-02.
    let autumn = "20251101T120000Z";
    for (format, text, want) in [
        (Format::CronPosix2017, "30 1 2 11 *", "20251102T053000Z"),
        (Format::CronKubernetes, "30 1 2 11 *", "20251102T053000Z"),
        (Format::CronTemporal, "30 1 2 11 *", "20251102T053000Z"),
        (Format::CronQuartz, "0 30 1 2 11 ?", "20251102T063000Z"),
    ] {
        assert_eq!(
            next(format, text, NEW_YORK, autumn),
            Ok(at(want)),
            "{format:?}"
        );
    }
}

#[test]
fn named_policies() {
    let day = |text, name| {
        let handle = open(
            Format::CronPosix2017,
            text,
            None,
            NEW_YORK,
            Some(name),
            None,
        )
        .unwrap();
        let (lo, hi) = ("20250301T000000Z", "20251201T000000Z");
        handle.between(at(lo), at(hi), 10, EFFORT).map(|p| p.items)
    };
    let gap = "30 2 9 3 *";
    let fold = "30 1 2 11 *";
    let (early, late) = (at("20251102T053000Z"), at("20251102T063000Z"));
    let forward = vec![at("20250309T073000Z")];
    for name in [
        NamedPolicy::PreTransition,
        NamedPolicy::PreTransitionElapsed,
    ] {
        assert_eq!(day(gap, name), Ok(forward.clone()));
        assert_eq!(day(fold, name), Ok(vec![early]));
    }
    for name in [NamedPolicy::LiteralClock, NamedPolicy::LiteralClockElapsed] {
        assert_eq!(day(gap, name), Ok(vec![]));
        assert_eq!(day(fold, name), Ok(vec![early, late]));
    }
    assert_eq!(day(gap, NamedPolicy::SkipLater), Ok(vec![]));
    assert_eq!(day(fold, NamedPolicy::SkipLater), Ok(vec![late]));
    let status = |text| day(text, NamedPolicy::Reject).unwrap_err().status;
    assert_eq!(status(gap), Status::MissingTime);
    assert_eq!(status(fold), Status::RepeatedTime);
}

/// Every query agrees with the API of the format, faults included.
#[test]
fn cron_agrees_with_the_format_api() {
    let dialects = [
        (Format::CronPosix2017, Dialect::Posix2017),
        (Format::CronVixie, Dialect::Vixie),
        (Format::CronQuartz, Dialect::Quartz),
        (Format::CronEventBridge, Dialect::EventBridge),
        (Format::CronKubernetes, Dialect::Kubernetes),
        (Format::CronTemporal, Dialect::Temporal),
    ];
    let texts = [
        "30 1 * * *",
        "*/20 1-3 * * *",
        "0 0 * 2 1",
        "0 0 */2 * 1",
        "30 2 1,,9 * ?",
        "@hourly",
        "@reboot",
        "0 30 2 ? * SUN",
        "0 30 1 L * ?",
        "30 1 ? * 1 *",
        "cron(0 9 * * ? 2025)",
        "TZ=America/New_York 0 9 * * 1-5",
        "TZ=Europe/Paris 0 9 * * *",
        "@every 1h",
        "",
        "99 * * * *",
    ];
    let skip_later = Policy {
        gap: Gap::Skip,
        overlap: Overlap::Later,
        ..PRE_TRANSITION
    };
    let reject = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    let policies = [
        (None, None),
        (Some(NamedPolicy::PreTransition), Some(PRE_TRANSITION)),
        (Some(NamedPolicy::LiteralClock), Some(LITERAL_CLOCK)),
        (Some(NamedPolicy::SkipLater), Some(skip_later)),
        (Some(NamedPolicy::Reject), Some(reject)),
    ];
    let cursors = ["20250308T120000Z", "20251101T120000Z", "20251102T053000Z"];
    let iana = IanaZone::load("America/New_York").unwrap();
    let limits = Limits { work: 50, items: 3 };
    let mut answers = 0;
    for (format, dialect) in dialects {
        for text in texts {
            for (name, policy) in policies {
                for zone in [None, Some(&iana)] {
                    let cron = Cron::parse(dialect, text);
                    let plan = cron
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|c| match zone {
                            Some(z) => c.compile_in(z.as_zone(), policy),
                            None => c.compile(),
                        });
                    let handle = open(format, text, None, zone.and(NEW_YORK), name, None);
                    let (plan, handle) = match (plan, handle) {
                        (Ok(plan), Ok(handle)) => (plan, handle),
                        (plan, handle) => {
                            assert_eq!(handle.err(), plan.err().map(Stop::from), "{text}");
                            continue;
                        }
                    };
                    for cursor in cursors {
                        let from: Instant = cursor.parse().unwrap();
                        let to = Instant::from_unix(at(cursor) + 3 * 86_400).unwrap();
                        let (lo, hi) = (from.unix_seconds(), to.unix_seconds());
                        let next = plan.next(from, 50).map_err(Stop::from);
                        let got = handle.next(lo, 50);
                        match next {
                            Ok(Next::At(t)) => assert_eq!(got, Ok(t.unix_seconds())),
                            Ok(_) => assert_eq!(Status::of(&got), Status::Exhausted),
                            Err(stop) => assert_eq!(got, Err(stop)),
                        }
                        let previous = plan.previous(from, 50).map_err(Stop::from);
                        let got = handle.previous(lo, 50);
                        match previous {
                            Ok(Next::At(t)) => assert_eq!(got, Ok(t.unix_seconds())),
                            Ok(_) => assert_eq!(Status::of(&got), Status::Exhausted),
                            Err(stop) => assert_eq!(got, Err(stop)),
                        }
                        let matches = plan.matches(from, 50).map_err(Stop::from);
                        assert_eq!(handle.matches(lo, 50), matches);
                        let page = plan.between(from..to, limits);
                        let page = page.map(Page::from).map_err(Stop::from);
                        assert_eq!(handle.between(lo, hi, 3, 50), page);
                        if let Some(more) = page.ok().and_then(|p| p.more) {
                            let last = Instant::from_unix(more).unwrap();
                            let page = plan.resume(from..to, last, limits);
                            let page = page.map(Page::from).map_err(Stop::from);
                            assert_eq!(handle.resume(lo, hi, more, 3, 50), page);
                        }
                        answers += 1;
                    }
                }
            }
        }
    }
    assert!(answers > 300, "only {answers} comparisons");
}

/// docs/cron.md, "Previous occurrence", and the section of docs/host.md.
#[test]
fn previous_occurrences() {
    let previous = |format, text, zone, policy, before, effort| {
        open(format, text, None, zone, policy, None)
            .unwrap()
            .previous(at(before), effort)
    };
    let quartz = "0 30 1 * * ?";
    // 01:30 repeats on 2 November 2025, at 05:30Z and 06:30Z.
    let noon = "20251102T120000Z";
    for (policy, before, want) in [
        (None, noon, "20251102T063000Z"),
        (None, "20251102T063000Z", "20251101T053000Z"),
        (
            Some(NamedPolicy::LiteralClock),
            "20251102T063000Z",
            "20251102T053000Z",
        ),
        (Some(NamedPolicy::PreTransition), noon, "20251102T053000Z"),
    ] {
        let got = previous(Format::CronQuartz, quartz, NEW_YORK, policy, before, EFFORT);
        assert_eq!(got, Ok(at(want)), "{policy:?} {before}");
    }
    let status = |r: Result<i64, Stop>| r.map_err(|s| (s.status, s.detail)).unwrap_err();
    let reject = Some(NamedPolicy::Reject);
    let gap = "30 2 * * *";
    let plain = |status| (status, Detail::None);
    let vixie = |text, zone, policy, before, effort| {
        status(previous(
            Format::CronVixie,
            text,
            zone,
            policy,
            before,
            effort,
        ))
    };
    assert_eq!(
        vixie(gap, NEW_YORK, reject, "20250309T120000Z", EFFORT),
        plain(Status::MissingTime)
    );
    assert_eq!(
        vixie("30 1 * * *", NEW_YORK, reject, noon, EFFORT),
        plain(Status::RepeatedTime)
    );
    assert_eq!(
        vixie("0 0 1 1 *", None, None, "00010101T000000Z", EFFORT),
        plain(Status::Exhausted)
    );
    // No date matches, and that is still not KnownEmpty.
    assert_eq!(
        vixie("0 0 31 2 *", None, None, noon, EFFORT),
        plain(Status::Exhausted)
    );
    assert_eq!(
        vixie(gap, None, None, noon, 0),
        plain(Status::BudgetExceeded)
    );
    // Quartz selects years through 2199.
    let every_second = open(Format::CronQuartz, "* * * * * ? *", None, None, None, None).unwrap();
    let last = at("21991231T235959Z");
    assert_eq!(every_second.previous(253_402_300_799, EFFORT), Ok(last));
    // The RRULE formats have no such query, whatever they hold.
    let other = (Status::Unsupported, Detail::PreviousQuery);
    for text in ["", "DTSTART:20250101T000000Z\nRRULE:FREQ=DAILY"] {
        assert_eq!(status(previous(FRAGMENT, text, None, None, noon, 0)), other);
    }
    let start = Some("20250101T000000Z");
    let value = open(VALUE, "FREQ=DAILY", start, None, None, None).unwrap();
    assert_eq!(status(value.previous(at(noon), EFFORT)), other);
    let stop = value.previous(at(noon), EFFORT).unwrap_err();
    assert_eq!((stop.status.code(), stop.detail.code()), (4, 6));
    assert_eq!(
        status(value.previous(i64::MAX, EFFORT)),
        plain(Status::OutOfRange)
    );
}

/// Once a limit suffices, every larger one gives the same answer.
#[test]
fn more_effort_never_loses_an_answer() {
    let zoned = |rule: &str| format!("DTSTART;TZID=America/New_York:20250103T013000\nRRULE:{rule}");
    let texts = [
        zoned("FREQ=DAILY"),
        zoned("FREQ=DAILY;COUNT=400"),
        zoned("FREQ=MINUTELY;INTERVAL=45"),
        zoned("FREQ=MONTHLY;BYDAY=1FR;COUNT=20"),
        zoned("FREQ=DAILY;BYHOUR=1,2") + "\nEXDATE;TZID=America/New_York:20251103T013000",
    ];
    let rules = texts.iter().map(|t| (FRAGMENT, t.as_str()));
    let crons = [
        (Format::CronVixie, "30 1 * * *"),
        (Format::CronKubernetes, "*/15 1-2 * 3,11 0"),
        (Format::CronQuartz, "0 30 1 LW * ?"),
    ];
    let after = at("20251101T120000Z");
    let end = after + 5 * 86_400;
    for (format, text) in rules.chain(crons) {
        for policy in [
            None,
            Some(NamedPolicy::LiteralClock),
            Some(NamedPolicy::Reject),
        ] {
            let handle = open(format, text, None, NEW_YORK, policy, None).unwrap();
            let run = |effort| {
                (
                    handle.next(after, effort),
                    handle.matches(after + 17 * 3600 + 1800, effort),
                    handle.between(after, end, 4, effort),
                )
            };
            let full = run(u32::MAX);
            let spent = |s: Status| s == Status::BudgetExceeded;
            assert!(!spent(Status::of(&full.0)) && !spent(Status::of(&full.2)));
            let mut answered = [false; 3];
            // Every limit up to the first that suffices, then doubled ones.
            let mut effort = 0u32;
            while effort < u32::MAX {
                let part = run(effort);
                let same = [part.0 == full.0, part.1 == full.1, part.2 == full.2];
                let codes = [
                    Status::of(&part.0),
                    Status::of(&part.1),
                    Status::of(&part.2),
                ];
                for i in 0..3 {
                    assert!(same[i] || spent(codes[i]), "{text}: {part:?}");
                    assert!(same[i] || !answered[i], "{text}: lost at {effort}");
                    answered[i] = same[i];
                }
                effort = if answered == [true; 3] {
                    effort.saturating_mul(2)
                } else {
                    effort + 1
                };
            }
            assert_eq!(answered, [true; 3], "{text}");
        }
    }
}

#[test]
fn more_effort_never_loses_a_previous_answer() {
    for (format, text) in [
        (Format::CronVixie, "30 1 * * *"),
        (Format::CronKubernetes, "*/15 1-2 * 3,11 0"),
        (Format::CronQuartz, "0 30 1 LW * ?"),
    ] {
        for policy in [None, Some(NamedPolicy::Reject)] {
            let handle = open(format, text, None, NEW_YORK, policy, None).unwrap();
            let before = at("20251104T120000Z");
            let full = handle.previous(before, u32::MAX);
            let first = (0..).find(|&e| handle.previous(before, e) == full).unwrap();
            assert!(first > 0, "{text}");
            for effort in 0..first {
                let status = Status::of(&handle.previous(before, effort));
                assert_eq!(status, Status::BudgetExceeded, "{text} {effort}");
            }
            for effort in (0..32).map(|bit| 1u32 << bit).filter(|&e| e >= first) {
                assert_eq!(handle.previous(before, effort), full, "{text} {effort}");
            }
        }
    }
}

#[test]
fn names_round_trip() {
    for &format in Format::ALL {
        assert_eq!(Format::from_name(format.name()), Ok(format));
    }
    for &policy in NamedPolicy::ALL {
        assert_eq!(NamedPolicy::from_name(policy.name()), Ok(policy));
    }
    let stop = Format::from_name("Cron-Vixie").unwrap_err();
    assert_eq!(
        (stop.status, stop.detail),
        (Status::Unsupported, Detail::UnknownFormat)
    );
    let stop = NamedPolicy::from_name("").unwrap_err();
    assert_eq!(
        (stop.status, stop.detail),
        (Status::Unsupported, Detail::UnknownPolicy)
    );
    assert_eq!(Stop::from(Error::MissingZone).to_string(), "missing-zone");
}

#[test]
fn reported_versions() {
    let versions = versions();
    let manifest = include_str!("../../Cargo.toml");
    let line = format!("\nversion = \"{}\"\n", versions.engine);
    assert!(
        manifest.contains(&line),
        "update ENGINE in host/src/format.rs"
    );
    let zone = IanaZone::load("America/New_York").unwrap();
    assert_eq!(versions.tzdb, zone.as_zone().version());
    assert!(!versions.tzdb.is_empty());
    let formats: Vec<_> = versions.profiles.iter().map(|p| p.0).collect();
    assert_eq!(formats, Format::ALL);

    // The contract names every format with its profile, and every policy.
    let contract = include_str!("../../docs/host.md");
    let has = |start: String, end: String| {
        let mut lines = contract.lines();
        lines.any(|l| l.starts_with(&start) && l.ends_with(&end))
    };
    for (format, profile) in versions.profiles {
        assert!(has(
            format!("| `{}` |", format.name()),
            format!("| `{profile}` |")
        ));
    }
    for policy in NamedPolicy::ALL {
        assert!(has(format!("| `{}` |", policy.name()), "|".into()));
    }
    #[cfg(feature = "ical")]
    {
        let profile = include_str!("../../docs/icalendar.md");
        let reported = format!("reports as `{}`", versions.icalendar);
        assert!(profile.contains(&reported));
    }
}
