//! Cron labels at changes of a day. A missing label can project to an instant
//! a day before the change, so a window that ends before the change can need
//! it. See "Labels that a window needs" in docs/cron.md. Every value here is
//! derived by hand from the offsets in the comments.
//!
//! Apia changed from UTC-10 to UTC+14 on 2011-12-30 at 10:00Z and had no
//! December 30. That day's 03:00 projects to 2011-12-29T13:00Z with the new
//! offset and to 2011-12-30T13:00Z with the old one.
#![cfg(feature = "recurrence")]

use occura::recurrence::cron::{Cron, CronPlan, Dialect};
use occura::recurrence::temporal::{Calendar, CronString, Field, Range, Spec, SpecPlan};
use occura::recurrence::*;

const WORK: usize = 100_000;
const HOUR: i32 = 3600;
const DAILY: &str = "0 3 * * *";
const LEFT_OUT: &str = "0 3 30 12 *";
/// A window that starts more than four days before the change and ends just
/// after the first projection of the missing 03:00.
const WINDOW: (&str, &str) = ("20111226T090000Z", "20111229T130001Z");

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}
fn all(texts: &[&str]) -> Vec<Instant> {
    texts.iter().map(|t| at(t)).collect()
}
fn limits(items: usize) -> Limits {
    Limits { items, work: WORK }
}
/// A caller's table and, with the feature, the bundled zone.
fn zones(name: &str, before: i32, change: &str, after: i32) -> Vec<Zone> {
    let change = Transition {
        at: at(change),
        offset: after,
    };
    vec![
        Zone::new(name, "by hand", before, &[change]).unwrap(),
        #[cfg(feature = "iana")]
        IanaZone::load(name).unwrap().as_zone(),
    ]
}
fn apia() -> Vec<Zone> {
    zones("Pacific/Apia", -10 * HOUR, "20111230T100000Z", 14 * HOUR)
}
fn gap(gap: Gap) -> Policy {
    Policy {
        gap,
        ..PRE_TRANSITION
    }
}
fn overlap(overlap: Overlap) -> Policy {
    Policy {
        overlap,
        ..PRE_TRANSITION
    }
}
fn cron(text: &str, zone: &Zone, policy: Policy) -> CronPlan {
    let cron = Cron::parse(Dialect::Posix2017, text).unwrap();
    cron.compile_in(zone.clone(), Some(policy)).unwrap()
}
fn spec(text: &str) -> Spec {
    let text = CronString::parse(text).unwrap();
    Spec::new().cron_string(text).unwrap()
}
fn temporal(text: &str, zone: &Zone, policy: Policy) -> SpecPlan {
    spec(text).compile_in(zone.clone(), Some(policy)).unwrap()
}
fn set(text: &str, zone: &Zone, policy: Policy) -> RecurrenceSet {
    RecurrenceSet::new().include(cron(text, zone, policy))
}
/// The starts of a page of `between` from each kind of plan.
fn between(
    text: &str,
    zone: &Zone,
    policy: Policy,
    (from, to): (&str, &str),
) -> [Result<Vec<Instant>, Error>; 3] {
    let window = || at(from)..at(to);
    [
        cron(text, zone, policy).between(window(), limits(100)),
        temporal(text, zone, policy).between(window(), limits(100)),
        set(text, zone, policy).between(window(), limits(100)),
    ]
    .map(|page| page.map(|page| page.items))
}
fn starts(page: Result<Spans, Error>) -> Result<Vec<Instant>, Error> {
    page.map(|page| page.items().iter().map(|item| item.start()).collect())
}

/// 13:00Z of December 29 is before the end of the window, and no start is
/// after it. The start at 13:00Z itself comes from the label of December 29. A
/// set asks again from the second after each start, so it fails only when the
/// window has a second after that one.
#[test]
fn between_fails_at_the_day_left_out() {
    for zone in apia() {
        let missing = Err(Error::MissingTime);
        let [cron_page, spec_page, set_page] = between(DAILY, &zone, gap(Gap::Error), WINDOW);
        assert_eq!((cron_page, spec_page), (missing.clone(), missing.clone()));
        assert_eq!(set_page.unwrap().len(), 4);
        let longer = (WINDOW.0, "20111229T130002Z");
        for page in between(DAILY, &zone, gap(Gap::Error), longer) {
            assert_eq!(page, missing);
        }
        for page in between(LEFT_OUT, &zone, gap(Gap::Error), WINDOW) {
            assert_eq!(page, Err(Error::MissingTime));
        }
        // One second earlier the label projects to the end of the window.
        let three = all(&["20111226T130000Z", "20111227T130000Z", "20111228T130000Z"]);
        for page in between(
            DAILY,
            &zone,
            gap(Gap::Error),
            (WINDOW.0, "20111229T130000Z"),
        ) {
            assert_eq!(page, Ok(three.clone()));
        }
        // The lookahead of a page of three is that same instant.
        let page =
            cron(DAILY, &zone, gap(Gap::Error)).between(at(WINDOW.0)..at(WINDOW.1), limits(3));
        let more = Some(at("20111228T130000Z"));
        assert_eq!(page, Ok(Page { items: three, more }));
    }
}

/// The policy that takes the first projection makes an occurrence of it. The
/// others have none before the change.
#[test]
fn between_finds_the_label_shifted_backward() {
    for zone in apia() {
        for (choice, want) in [
            (Gap::ShiftBackward, &["20111229T130000Z"][..]),
            (Gap::ShiftForward, &[]),
            (Gap::Transition, &[]),
            (Gap::Skip, &[]),
        ] {
            for page in between(LEFT_OUT, &zone, gap(choice), WINDOW) {
                assert_eq!(page, Ok(all(want)), "{choice:?}");
            }
        }
    }
}

/// The first label left out, 00:00, projects to 10:00Z of December 29. Until
/// then there is a start each hour, 73 from 09:00Z of December 26 on. That
/// instant is a start as well, of the 00:00 of December 29.
#[test]
fn between_fails_at_the_first_hour_left_out() {
    const HOURLY: &str = "0 * * * *";
    for zone in apia() {
        let to = |end| ("20111226T090000Z", end);
        for page in between(HOURLY, &zone, gap(Gap::Error), to("20111229T100000Z")) {
            let page = page.unwrap();
            assert_eq!(page.len(), 73);
            assert_eq!(page.last(), Some(&at("20111229T090000Z")));
        }
        let missing = Err(Error::MissingTime);
        let [cron, spec, _] = between(HOURLY, &zone, gap(Gap::Error), to("20111229T100001Z"));
        assert_eq!((cron, spec), (missing.clone(), missing.clone()));
        for page in between(HOURLY, &zone, gap(Gap::Error), to("20111229T100002Z")) {
            assert_eq!(page, missing);
        }
    }
}

/// `next` of a cron plan has no end, so it always came as far as the label. A
/// spec that ends at 13:00Z has one.
#[test]
fn next_finds_the_day_left_out() {
    let after = at(WINDOW.0);
    for zone in apia() {
        for (choice, want) in [
            (Gap::Error, Err(Error::MissingTime)),
            (Gap::ShiftBackward, Ok(Next::At(at("20111229T130000Z")))),
        ] {
            let plan = cron(LEFT_OUT, &zone, gap(choice));
            assert_eq!(plan.next(after, WORK), want);
            let ending = spec(LEFT_OUT).ending(at("20111229T130000Z"));
            let ending = ending.compile_in(zone.clone(), Some(gap(choice))).unwrap();
            assert_eq!(ending.next(after, WORK), want);
            assert_eq!(set(LEFT_OUT, &zone, gap(choice)).next(after, WORK), want);
            let ending = RecurrenceSet::new().include(ending);
            assert_eq!(ending.next(after, WORK), want);
        }
    }
}

/// A length of two days moves the start of the search back by 48 hours and the
/// width of the zone, 25 hours 30 minutes, to 09:30:01Z of December 26. The
/// starts on December 27 and 28 are in progress at 11:00Z of December 29.
#[test]
fn overlapping_fails_at_the_day_left_out() {
    let length = Length::nominal(2, 0);
    let window = || at("20111229T110000Z")..at("20111229T180000Z");
    let two = all(&["20111227T130000Z", "20111228T130000Z"]);
    for zone in apia() {
        let reject = gap(Gap::Error);
        let plan = cron(DAILY, &zone, reject).lasting(length).unwrap();
        let spec = temporal(DAILY, &zone, reject).lasting(length).unwrap();
        let set = RecurrenceSet::new().include(plan.clone());
        let missing = Err(Error::MissingTime);
        assert_eq!(starts(plan.overlapping(window(), limits(9))), missing);
        assert_eq!(starts(spec.overlapping(window(), limits(9))), missing);
        assert_eq!(starts(set.overlapping(window(), limits(9))), missing);
        // The lookahead of a page of two is the first projection.
        assert_eq!(
            starts(plan.overlapping(window(), limits(2))),
            Ok(two.clone())
        );

        let backward = gap(Gap::ShiftBackward);
        let plan = cron(LEFT_OUT, &zone, backward).lasting(length).unwrap();
        let spec = temporal(LEFT_OUT, &zone, backward).lasting(length).unwrap();
        let set = RecurrenceSet::new().include(plan.clone());
        let one = Ok(all(&["20111229T130000Z"]));
        assert_eq!(starts(plan.overlapping(window(), limits(9))), one);
        assert_eq!(starts(spec.overlapping(window(), limits(9))), one);
        assert_eq!(starts(set.overlapping(window(), limits(9))), one);
    }
}

/// With five days the cursor is where the search starts.
#[test]
fn resume_overlapping_fails_at_the_day_left_out() {
    let length = Length::nominal(5, 0);
    let window = || at("20111229T110000Z")..at("20111229T180000Z");
    let cursor = (at("20111226T090000Z"), at("20111226T090000Z"));
    for zone in apia() {
        let reject = gap(Gap::Error);
        let plan = cron(DAILY, &zone, reject).lasting(length).unwrap();
        let spec = temporal(DAILY, &zone, reject).lasting(length).unwrap();
        let missing = Err(Error::MissingTime);
        let page = plan.resume_overlapping(window(), cursor, limits(9));
        assert_eq!(starts(page), missing);
        let page = spec.resume_overlapping(window(), cursor, limits(9));
        assert_eq!(starts(page), missing);
        let set = RecurrenceSet::new().include(plan);
        let page = set.resume_overlapping(window(), cursor, limits(9));
        assert_eq!(starts(page), missing);
    }
}

/// The mirror image. The last projection of the missing 03:00 is 13:00Z of
/// December 30, a start of the label of December 31. The cursor of 2012-01-04
/// is more than five days after the change.
#[test]
fn previous_finds_the_day_left_out() {
    for zone in apia() {
        let daily = cron(DAILY, &zone, gap(Gap::Error));
        let hit = |t| Ok(Next::At(at(t)));
        // e = r = 13:00Z of December 29 is not before the first cursor.
        for (before, want) in [
            ("20111229T130000Z", hit("20111228T130000Z")),
            ("20111229T130001Z", Err(Error::MissingTime)),
            ("20111230T130000Z", Err(Error::MissingTime)),
            ("20111230T130001Z", hit("20111230T130000Z")),
        ] {
            assert_eq!(daily.previous(at(before), WORK), want, "{before}");
        }
        for before in ["20111231T000000Z", "20120104T120000Z", "20120110T000000Z"] {
            for (choice, want) in [
                (Gap::Error, Err(Error::MissingTime)),
                (Gap::ShiftForward, hit("20111230T130000Z")),
                (Gap::Transition, hit("20111230T100000Z")),
                (Gap::ShiftBackward, hit("20111229T130000Z")),
            ] {
                let plan = cron(LEFT_OUT, &zone, gap(choice));
                assert_eq!(plan.previous(at(before), WORK), want, "{before} {choice:?}");
            }
        }
    }
}

/// The other days left out since 1970. The first projection of the 03:00 of
/// each is two seconds before the end of the window.
#[test]
fn other_days_left_out() {
    for (name, before, change, after, from, to) in [
        // Left out August 21, 1993.
        (
            "Pacific/Kwajalein",
            -12,
            "19930821T120000Z",
            12,
            "19930817T090000Z",
            "19930820T150002Z",
        ),
        // Left out December 31, 1994, also the next one.
        (
            "Pacific/Kiritimati",
            -10,
            "19941231T100000Z",
            14,
            "19941227T090000Z",
            "19941230T130002Z",
        ),
        (
            "Pacific/Kanton",
            -11,
            "19941231T110000Z",
            13,
            "19941227T100000Z",
            "19941230T140002Z",
        ),
        // Left out December 30, 2011.
        (
            "Pacific/Fakaofo",
            -11,
            "20111230T110000Z",
            13,
            "20111226T100000Z",
            "20111229T140002Z",
        ),
    ] {
        for zone in zones(name, before * HOUR, change, after * HOUR) {
            for page in between(DAILY, &zone, gap(Gap::Error), (from, to)) {
                assert_eq!(page, Err(Error::MissingTime), "{name}");
            }
            for page in between(DAILY, &zone, gap(Gap::Skip), (from, to)) {
                assert_eq!(page.unwrap().len(), 4, "{name}");
            }
        }
    }
}

/// Kwajalein changed from UTC+11 to UTC-12 on 1969-09-30 at 13:00Z, so that
/// day had 01:00 to 24:00 twice. Its 03:00 is 16:00Z of September 29 and 15:00Z
/// of September 30. A Temporal spec starts in 1970, so it has no part here.
#[test]
fn a_day_repeated_in_kwajalein() {
    let in_1969 = |zone: &Zone, choice, window| {
        let [cron, _, set] = between(DAILY, zone, overlap(choice), window);
        [cron, set]
    };
    let early = "19690929T160000Z";
    let late = "19690930T150000Z";
    let three = ["19690926T160000Z", "19690927T160000Z", "19690928T160000Z"];
    let four = [three[0], three[1], three[2], early];
    for zone in zones(
        "Pacific/Kwajalein",
        11 * HOUR,
        "19690930T130000Z",
        -12 * HOUR,
    ) {
        // The window up to the first image, and one from the second on.
        for (choice, first, second) in [
            (Overlap::Earlier, &four[..], &[][..]),
            (Overlap::Later, &three[..], &[late][..]),
            (Overlap::Both, &four[..], &[late][..]),
            (Overlap::Skip, &three[..], &[][..]),
        ] {
            let window = ("19690926T090000Z", "19690929T160001Z");
            for page in in_1969(&zone, choice, window) {
                assert_eq!(page, Ok(all(first)), "{choice:?}");
            }
            let window = (late, "19691001T150000Z");
            for page in in_1969(&zone, choice, window) {
                assert_eq!(page, Ok(all(second)), "{choice:?}");
            }
        }
        let error = overlap(Overlap::Error);
        for (from, to, want) in [
            (
                "19690926T090000Z",
                "19690929T160001Z",
                Err(Error::RepeatedTime),
            ),
            ("19690926T090000Z", early, Ok(all(&three))),
            (late, "19691001T150000Z", Err(Error::RepeatedTime)),
            (
                "19690930T150001Z",
                "19691001T150001Z",
                Ok(all(&["19691001T150000Z"])),
            ),
        ] {
            let page = cron(DAILY, &zone, error).between(at(from)..at(to), limits(9));
            assert_eq!(page.map(|page| page.items), want, "{from} {to}");
        }
    }
}

/// Apia had July 4, 1892 twice. It changed from UTC+12:33:04 to UTC-11:26:56 at
/// 11:26:56Z of that day. The 03:00 of July 4 is 14:26:56Z of July 3 and of July 4.
#[test]
fn a_day_repeated_in_apia() {
    for zone in zones("Pacific/Apia", 45_184, "18920704T112656Z", -41_216) {
        let window = || at("18920630T100000Z")..at("18920703T142657Z");
        let three = ["18920630T142656Z", "18920701T142656Z", "18920702T142656Z"];
        let four = [three[0], three[1], three[2], "18920703T142656Z"];
        for (choice, want) in [
            (Overlap::Earlier, Ok(all(&four))),
            (Overlap::Later, Ok(all(&three))),
            (Overlap::Both, Ok(all(&four))),
            (Overlap::Skip, Ok(all(&three))),
            (Overlap::Error, Err(Error::RepeatedTime)),
        ] {
            let page = cron(DAILY, &zone, overlap(choice)).between(window(), limits(9));
            assert_eq!(page.map(|page| page.items), want, "{choice:?}");
        }
        let both = cron(DAILY, &zone, overlap(Overlap::Both));
        let second = at("18920704T142656Z");
        assert_eq!(
            both.next(at("18920703T142656Z"), WORK),
            Ok(Next::At(second))
        );
        assert_eq!(both.previous(second, WORK), Ok(Next::At(at(four[3]))));
    }
}

/// One wall-clock time of December 29, 2011, which has the offset -10.
fn on_the_29th(hour: i32, minute: i32, second: i32) -> Calendar {
    [
        (Field::Hour, hour),
        (Field::Minute, minute),
        (Field::Second, second),
        (Field::DayOfMonth, 29),
        (Field::Month, 12),
        (Field::Year, 2011),
    ]
    .into_iter()
    .fold(Calendar::daily(), |calendar, (field, value)| {
        calendar.with(field, &[Range::value(value)]).unwrap()
    })
}
fn compiled(spec: Spec, zone: &Zone) -> SpecPlan {
    spec.compile_in(zone.clone(), Some(gap(Gap::Error)))
        .unwrap()
}
/// 23:00 of December 29 is 09:00Z of December 30. The missing 23:00 of December 30
/// projects first to that instant too, and last to 09:00Z of December 31.
const LATE: &str = "0 23 * * *";
const NINE: &str = "20111230T090000Z";
const BEFORE_NINE: &str = "20111230T085959Z";
/// Daily at 23:00 without December 29.
fn without_the_29th() -> Spec {
    spec(LATE).exclude(on_the_29th(23, 0, 0)).unwrap()
}

/// "If `next` returns no start, its cutoff is the end of the bounds, also after an excluded
/// start in their last second." A query that begins after the bounds searches nothing.
#[test]
fn next_fails_after_an_excluded_start_in_the_last_second() {
    for zone in apia() {
        for end in [NINE, "20111230T090001Z"] {
            let plan = compiled(without_the_29th().ending(at(end)), &zone);
            for after in ["20111229T090000Z", BEFORE_NINE] {
                let next = plan.next(at(after), WORK);
                assert_eq!(next, Err(Error::MissingTime), "{after} to {end}");
            }
            assert_eq!(plan.next(at(end), 0), Ok(Next::Exhausted), "to {end}");
        }
        // Without the exclusion the start is the answer, and the cutoff.
        let plan = compiled(spec(LATE).ending(at(NINE)), &zone);
        assert_eq!(plan.next(at(BEFORE_NINE), WORK), Ok(Next::At(at(NINE))));
        // Another policy drops the label.
        for choice in [Gap::Skip, Gap::Transition] {
            let plan = without_the_29th().ending(at(NINE));
            let plan = plan.compile_in(zone.clone(), Some(gap(choice))).unwrap();
            let next = plan.next(at(BEFORE_NINE), WORK);
            assert_eq!(next, Ok(Next::Exhausted), "{choice:?}");
        }
    }
}

/// The bounds end at 08:59:59Z with the excluded start 22:59:59. The missing 23:00 projects
/// first to the second after them, which is the cutoff.
#[test]
fn next_passes_over_a_label_one_second_after_the_bounds() {
    let wide = || {
        let spec = spec(LATE).calendar(on_the_29th(22, 59, 59)).unwrap();
        let spec = spec.exclude(on_the_29th(22, 59, 59)).unwrap();
        spec.exclude(on_the_29th(23, 0, 0)).unwrap()
    };
    for zone in apia() {
        let after = at("20111230T085958Z");
        let plan = compiled(wide().ending(at(BEFORE_NINE)), &zone);
        assert_eq!(plan.next(after, WORK), Ok(Next::Exhausted));
        let set = RecurrenceSet::new().include(plan);
        assert_eq!(set.next(after, WORK), Ok(Next::Exhausted));
        // A window that ends there, over wider bounds.
        let set = RecurrenceSet::new().include(compiled(wide(), &zone));
        let page = set.between(at(BEFORE_NINE)..at(NINE), limits(9));
        assert_eq!(page.map(|page| page.items), Ok(vec![]));
        // One second more reaches the label.
        let plan = compiled(wide().ending(at(NINE)), &zone);
        assert_eq!(plan.next(after, WORK), Err(Error::MissingTime));
    }
}

type Add = fn(RecurrenceSet, &Zone, &Spec) -> RecurrenceSet;

/// A set in each order of its members: the spec, a daily rule of UTC without a start near
/// the window, a cron plan with the start 09:00Z on another day, and an excluded rule.
fn sets(zone: &Zone, of: &Spec) -> Vec<RecurrenceSet> {
    fn rule(text: &str) -> Plan {
        Schedule::parse(text).unwrap().compile().unwrap()
    }
    let members: [Add; 4] = [
        |set, zone, of| set.include(compiled(of.clone(), zone)),
        |set, _, _| set.include(rule("DTSTART:20111201T060000Z\nRRULE:FREQ=DAILY;COUNT=9")),
        |set, zone, _| set.include(cron("0 23 1 1 *", zone, gap(Gap::Skip))),
        |set, _, _| set.exclude(rule("DTSTART:20111201T070000Z\nRRULE:FREQ=DAILY;COUNT=9")),
    ];
    let mut sets = Vec::new();
    for code in 0..4usize.pow(4) {
        let order: Vec<_> = (0..4).map(|i| code / 4usize.pow(i) % 4).collect();
        if (0..4).all(|member| order.contains(&member)) {
            let set = RecurrenceSet::new();
            sets.push(order.iter().fold(set, |set, &i| members[i](set, zone, of)));
        }
    }
    assert_eq!(sets.len(), 24);
    sets
}

/// "A set fails only where one of those member queries fails." The query of the spec has no
/// start to answer, so its cutoff is the end of the window or of the bounds.
#[test]
fn a_set_fails_with_a_spec_after_its_excluded_start() {
    let missing = Err(Error::MissingTime);
    for zone in apia() {
        let bounded = without_the_29th().ending(at(NINE));
        for set in sets(&zone, &bounded) {
            assert_eq!(set.next(at(BEFORE_NINE), WORK), Err(Error::MissingTime));
            for from in [NINE, BEFORE_NINE] {
                let window = || at(from)..at("20111230T120000Z");
                let page = set.between(window(), limits(9));
                assert_eq!(page.map(|page| page.items), missing);
                assert_eq!(starts(set.overlapping(window(), limits(9))), missing);
            }
            let window = at(BEFORE_NINE)..at("20111230T120000Z");
            let page = set.resume(window, at(BEFORE_NINE), limits(9));
            assert_eq!(page.map(|page| page.items), missing);
            // After the bounds the spec searches nothing.
            let page = set.between(at("20111230T090001Z")..at("20111230T120000Z"), limits(9));
            assert_eq!(page.map(|page| page.items), Ok(vec![]));
            assert_eq!(set.matches(at(NINE), WORK), Ok(false));
        }
        // The window ends after that second, and the bounds do not.
        for set in sets(&zone, &without_the_29th()) {
            let window = || at(BEFORE_NINE)..at("20111230T090001Z");
            let page = set.between(window(), limits(9));
            assert_eq!(page.map(|page| page.items), missing);
            assert_eq!(starts(set.overlapping(window(), limits(9))), missing);
            // The label is not before the end of this one.
            let page = set.between(at("20111230T080000Z")..at(NINE), limits(9));
            assert_eq!(page.map(|page| page.items), Ok(vec![]));
        }
    }
}

/// Here the set excludes the start and the spec has it, so the query of the spec is
/// answered, and nothing is left to search after that start.
#[test]
fn a_set_passes_over_a_label_at_a_start_that_it_excludes() {
    for zone in apia() {
        let of = on_the_29th(23, 0, 0);
        let excluded = compiled(Spec::new().calendar(of).unwrap(), &zone);
        let plan = compiled(spec(LATE).ending(at(NINE)), &zone);
        let set = RecurrenceSet::new().include(plan).exclude(excluded);
        assert_eq!(set.next(at(BEFORE_NINE), WORK), Ok(Next::Exhausted));
        let page = set.between(at(NINE)..at("20111230T120000Z"), limits(9));
        assert_eq!(page.map(|page| page.items), Ok(vec![]));
    }
}

/// "The same holds if an exclusion calendar removes that start: `matches` is then false, as
/// in a set of this plan and its exclusions. A plan of an RRULE with an EXDATE there fails."
#[test]
fn matches_at_an_excluded_start_beside_a_missing_label() {
    for zone in apia() {
        // The start is of one calendar and the missing label of another, or both of one.
        let other = spec("0 23 30 12 *").calendar(on_the_29th(23, 0, 0));
        for of in [other.unwrap(), spec(LATE)] {
            let start = compiled(of.clone(), &zone);
            assert_eq!(start.matches(at(NINE), WORK), Ok(true));
            let plan = compiled(of.exclude(on_the_29th(23, 0, 0)).unwrap(), &zone);
            assert_eq!(plan.matches(at(NINE), WORK), Ok(false));
        }
        let daily =
            "DTSTART;TZID=Pacific/Apia:20111227T230000\nRRULE:FREQ=DAILY;UNTIL=20120105T090000Z";
        let without = format!("{daily}\nEXDATE;TZID=Pacific/Apia:20111229T230000");
        for (text, want) in [(daily, Ok(true)), (&without, Err(Error::MissingTime))] {
            let schedule = Schedule::parse(text).unwrap();
            let plan = schedule.compile_in(zone.clone(), gap(Gap::Error));
            assert_eq!(plan.unwrap().matches(at(NINE), WORK), want, "{text}");
        }
    }
}

/// The same for a repeated label. An exclusion with that label would fail itself, so here it
/// has the start by a missing label that the policy shifts there.
///
/// The offset is -23 h, +23 h from November 14, 2023 at 00:00Z, and -23 h again from
/// November 16 at 00:00Z. The clock leaves out November 13 from 01:00 to November 14 at
/// 23:00, and has November 15 from 01:00 to November 16 at 23:00 twice. The missing 04:00 of
/// November 13 shifts forward with the offset -23 h, to 03:00Z of November 14. The repeated
/// 02:00 of November 15 is 03:00Z of November 14 and 01:00Z of November 16.
#[test]
fn next_fails_for_a_repeated_label_at_an_excluded_start() {
    let changes = [
        ("20231114T000000Z", 23 * HOUR),
        ("20231116T000000Z", -23 * HOUR),
    ];
    let changes = changes.map(|(change, offset)| Transition {
        at: at(change),
        offset,
    });
    let zone = Zone::new("Test/Far", "by hand", -23 * HOUR, &changes).unwrap();
    let excluded = [
        (Field::Hour, 4),
        (Field::DayOfMonth, 13),
        (Field::Month, 11),
    ]
    .into_iter()
    .fold(Calendar::daily(), |calendar, (field, value)| {
        calendar.with(field, &[Range::value(value)]).unwrap()
    });
    let (start, before) = (at("20231114T030000Z"), at("20231114T025958Z"));
    let plan = |spec: Spec, overlap| {
        let policy = Policy {
            overlap,
            ..gap(Gap::ShiftForward)
        };
        let spec = spec.ending(start);
        spec.compile_in(zone.clone(), Some(policy)).unwrap()
    };
    let both = || spec("0 2,4 * * *");
    let without = || both().exclude(excluded.clone()).unwrap();
    let repeated = Err(Error::RepeatedTime);
    assert_eq!(plan(without(), Overlap::Error).next(before, WORK), repeated);
    let set = RecurrenceSet::new().include(plan(without(), Overlap::Error));
    assert_eq!(set.next(before, WORK), repeated);
    // Without the exclusion 03:00Z is the answer, and without the error nothing is.
    let answer = plan(both(), Overlap::Error).next(before, WORK);
    assert_eq!(answer, Ok(Next::At(start)));
    let answer = plan(without(), Overlap::Later).next(before, WORK);
    assert_eq!(answer, Ok(Next::Exhausted));
}
