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
use occura::recurrence::temporal::{CronString, Spec, SpecPlan};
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
