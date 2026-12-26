//! Event ends and the overlap query: hand-derived cases and properties of the
//! independent model. Only `duration_evaluator` uses Occura. It compares the
//! evaluator with the cases and the model. See "Event ends and overlap" in
//! docs/testing.md.
mod duration_cases;
mod duration_evaluator;
mod duration_periods;
mod duration_reference;
mod duration_sets;
mod set_models;

use duration_cases::{Ask, Case, Expect, Input, Member};
use duration_reference as plans;
use duration_reference::*;
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::cell::RefCell;
use std::collections::BTreeMap;

// ---------------------------------------------------------------- cases

/// `YYYYMMDDTHHMMSSZ` with an optional fraction before the Z.
fn bound(text: &str) -> Bounded {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, "Z"));
    let digits = fraction.trim_end_matches('Z');
    let nanos = format!("{digits:0<9}").parse().unwrap();
    let form = "%Y%m%dT%H%M%S";
    let whole = chrono::NaiveDateTime::parse_from_str(whole.trim_end_matches('Z'), form);
    Bounded::at(whole.unwrap().and_utc().timestamp(), nanos)
}

fn instant(text: &str) -> i64 {
    bound(text).floor()
}

fn shown(instant: i64) -> String {
    let time = chrono::DateTime::from_timestamp(instant, 0).unwrap();
    time.format("%Y%m%dT%H%M%SZ").to_string()
}

/// Zones are decoded once in each thread.
fn zone(name: &str) -> Zone {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zone>> = RefCell::default());
    let make = || match duration_cases::MADE_UP.iter().find(|z| z.0 == name) {
        Some((name, first, changes)) => {
            let changes: Vec<_> = changes.iter().map(|&(at, to)| (instant(at), to)).collect();
            Zone::table(name, *first, &changes)
        }
        None => Zone::load(name),
    };
    LOADED.with_borrow_mut(|loaded| loaded.entry(name.into()).or_insert_with(make).clone())
}

/// The zone of a DTEND can be one of these.
fn compiled_in(text: &str, own: &Zone, policy: Policy) -> Result<Plan, Fault> {
    let others = [
        "America/New_York",
        "Europe/Berlin",
        "Europe/London",
        "Pacific/Honolulu",
    ];
    read(text)?.compile_with(own, &others.map(zone), policy)
}

fn plan(input: Input, zone: &Zone, policy: Policy) -> Result<Plan, Fault> {
    match input {
        Input::Text(text) => compiled_in(text, zone, policy),
        Input::Attached(text, days, seconds) => {
            compiled_in(text, zone, policy)?.attach(Length::new(days, seconds))
        }
        Input::Starts(starts, days, seconds) => {
            let starts = starts.iter().map(|text| instant(text));
            let plan = Plan::from_starts(starts, zone, policy);
            match Length::new(days, seconds) {
                length if length == Length::default() => Ok(plan),
                length => plan.attach(length),
            }
        }
    }
}

fn source(members: &[Member]) -> Result<Source, Fault> {
    let one = |m: &Member| plan(m.input, &zone(m.zone), m.policy).map(Source::from);
    if let [only] = members {
        return one(only);
    }
    let side = |m: &Member| match m.included {
        true => Side::Include,
        false => Side::Exclude,
    };
    let members: Result<_, _> = members.iter().map(|m| Ok((side(m), one(m)?))).collect();
    Ok(Source::Set(members?))
}

fn rows(items: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |&(s, e): &(&str, &str)| (s.to_string(), e.to_string());
    items.iter().map(own).collect()
}

fn answer(case: &Case) -> String {
    let row = |(s, e): (i64, i64)| match e > LAST {
        true => (shown(s), "-".to_string()),
        false => (shown(s), shown(e)),
    };
    let source = match source(case.members) {
        Ok(source) => source,
        Err(fault) => return format!("{fault:?}"),
    };
    match case.ask {
        Ask::All => {
            let all = source.occurrences(LAST + 1).into_iter().map(row);
            format!("{:?}", all.collect::<Vec<_>>())
        }
        Ask::EndOf(start) => match source.end_of(instant(start)) {
            Ok(end) => format!("{:?}", end.map(shown)),
            Err(answer) => shown_failure(answer),
        },
        Ask::Window(from, to, items, after) => {
            let (from, to) = (bound(from), bound(to));
            let (window, after) = (Window { from, to }, after.map(instant));
            let answer = source.query(window, after, items);
            // The definition gives the same, except where a label is rejected.
            let rejected = [Fault::MissingTime, Fault::RepeatedTime].map(Answer::Fails);
            let several = matches!(answer, Answer::FailsWithOneOf(_));
            if !several && !rejected.contains(&answer) {
                assert_eq!(
                    source.filtered(window, after, items),
                    answer,
                    "{}",
                    case.name
                );
            }
            match answer {
                Answer::Page(page) => {
                    let items = page.items.into_iter().map(row).collect::<Vec<_>>();
                    format!("{:?}", (items, page.more.map(shown)))
                }
                failure => shown_failure(failure),
            }
        }
    }
}

fn shown_failure(answer: Answer) -> String {
    match answer {
        Answer::Fails(fault) => format!("{fault:?}"),
        Answer::FailsWithOneOf(faults) => format!("{faults:?}"),
        other => format!("{other:?}"),
    }
}

fn expected(case: &Case) -> String {
    match case.expect {
        Expect::Ends(items) => format!("{:?}", rows(items)),
        Expect::Page(items, more) => format!("{:?}", (rows(items), more)),
        Expect::End(end) => format!("{end:?}"),
        Expect::Fails(fault) => format!("{fault:?}"),
    }
}

fn check(cases: &[Case]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter(|case| answer(case) != expected(case))
        .map(|c| {
            let (name, why) = (c.name, c.why);
            format!(
                "{name}: {why}\n  by hand {}\n  model   {}",
                expected(c),
                answer(c)
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn profile_examples() {
    check(duration_cases::PROFILE);
}

#[test]
fn ends_by_hand() {
    check(duration_cases::ENDS);
}

#[test]
fn queries_by_hand() {
    check(duration_cases::QUERIES);
}

#[test]
fn periods_and_utc_values_by_hand() {
    check(duration_cases::PERIODS);
}

/// The forms that #241 accepts.
#[test]
fn accepted_cases_by_hand() {
    check(duration_cases::ACCEPTED);
}

/// "An interface that takes one zone only cannot resolve another name and answers
/// `MissingZone`", before any label is resolved.
#[test]
fn the_zone_of_an_end_has_to_be_given() {
    let fault = |text: &str, others: &[&str]| {
        let others: Vec<Zone> = others.iter().map(|name| zone(name)).collect();
        let text = text.replace(' ', "\n");
        let own = zone("America/New_York");
        let plan = read(&text).unwrap().compile_with(&own, &others, STRICT);
        plan.err()
    };
    let end = "DTEND;TZID=Europe/Berlin:20240603T190000";
    let good = format!("DTSTART;TZID=America/New_York:20240603T120000 {end}");
    assert_eq!(fault(&good, &["Europe/Berlin"]), None);
    assert_eq!(fault(&good, &[]), Some(MISSING_ZONE));
    assert_eq!(fault(&good, &["Europe/London"]), Some(MISSING_ZONE));
    // March 10 02:30 is missing in New York.
    let gap = format!("DTSTART;TZID=America/New_York:20240310T023000 {end}");
    assert_eq!(fault(&gap, &[]), Some(MISSING_ZONE));
    assert_eq!(fault(&gap, &["Europe/Berlin"]), Some(Fault::MissingTime));
}

#[test]
fn outside_cases_by_hand() {
    check(duration_cases::OUTSIDE);
}

/// The members of these cases that fail are plans, sets and types of the caller.
#[test]
fn sets_with_a_member_that_fails() {
    let no_series = "A member is a series, which series.rs runs.";
    let of_series: &[&str] = &[
        "included-series-fails",
        "excluded-series-fails-at-its-own-override",
        "excluded-series-fails-beside-a-start",
        "excluded-series-has-the-start",
        "included-series-beside-a-failure",
        "series-and-plan-fail",
        "next-with-a-failing-series",
        "overlap-with-a-failing-series",
        "last-second-with-a-series",
        "one-second-more-with-a-series",
    ];
    let make = |input, zone: &Zone, policy| match input {
        set_models::Input::Text(text, ..) => {
            Ok(read(text).unwrap().compile(zone, policy).unwrap().into())
        }
        _ => Err(no_series),
    };
    let cannot = [
        (set_models::NO_WORK, set_models::BUDGET),
        (no_series, of_series),
        (set_models::NO_SPEC, set_models::TEMPORAL),
    ];
    set_models::check(&make, &cannot);
}

#[test]
fn window_table() {
    for (from, to, hour, zero) in duration_cases::WINDOWS {
        let window = Window {
            from: bound(from),
            to: bound(to),
        };
        for (length, meets) in [("\nDURATION:PT1H", hour), ("", zero)] {
            let text = format!("DTSTART:20240102T090000Z{length}");
            let plan = read(&text).unwrap().compile(&Zone::utc(), PRE_TRANSITION);
            let source = Source::from(plan.unwrap());
            let answer = source.query(window, None, 9);
            assert_eq!(source.filtered(window, None, 9), answer, "{from} {to}");
            let Answer::Page(page) = answer else {
                panic!("{from} {to} {text}: {answer:?}")
            };
            assert_eq!(page.items.len(), usize::from(meets), "{from} {to} {text}");
        }
    }
}

#[test]
fn reading_and_limits() {
    for &(case, text, want) in duration_cases::READING {
        let name = text.split_once("TZID=").map_or("UTC", |t| {
            let (name, _) = t.1.split_once(':').unwrap();
            name
        });
        let plan = compiled_in(text, &zone(name), duration_cases::READING_POLICY);
        let got = plan.map(|plan| (plan.length().days, plan.length().seconds));
        assert_eq!(got, want, "{case}: {text}");
    }
}

/// Every sentence is in the profile, and every row of its table of parameters
/// is a case with the same line and fault.
#[test]
fn date_lines_quote_the_profile() {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let profile = include_str!("../docs/rfc5545.md");
    let flat = words(profile);
    for (name, rule, ..) in duration_cases::DATE_LINES {
        assert!(flat.contains(rule), "{name}: {rule}");
    }
    let (_, table) = profile
        .split_once("| Line, after a DTSTART in New York | Error |")
        .unwrap();
    let rows = table.lines().skip(2);
    let rows: Vec<_> = rows.take_while(|row| row.starts_with("  |")).collect();
    assert_eq!(rows.len(), 9);
    for row in rows {
        let cells: Vec<_> = row.split('`').collect();
        let fault = cells[3].replace("Reason::", "");
        let found = duration_cases::DATE_LINES.iter().any(|case| {
            let line = case.3.split_once('\n').map(|(_, line)| line);
            line == Some(cells[1]) && case.4 == Err(fault.as_str())
        });
        assert!(found, "{row}");
    }
}

#[test]
fn date_lines_by_hand() {
    let zone = zone("America/New_York");
    let (mut wrong, mut unmodelled) = (Vec::new(), Vec::new());
    for &(name, _, why, text, want) in duration_cases::DATE_LINES {
        let source = read(text)
            .and_then(|fragment| fragment.compile(&zone, duration_cases::READING_POLICY))
            .map(Source::from);
        let got = source.map(|source| {
            let ends = source.occurrences(LAST + 1);
            ends.into_iter()
                .map(|(s, e)| (shown(s), shown(e)))
                .collect::<Vec<_>>()
        });
        if got == Err(Fault::NotModelled) {
            unmodelled.push(name);
            continue;
        }
        // The model has one `Invalid`, and names an `Unsupported` by its reason.
        let want = want.map(rows).map_err(|fault| match fault.split_once('(') {
            Some(("Invalid", _)) => "Invalid",
            Some((_, reason)) => reason.trim_end_matches(')'),
            None => fault,
        });
        let got = got.map_err(|fault| format!("{fault:?}"));
        if got != want.clone().map_err(String::from) {
            wrong.push(format!(
                "{name}: {why}\n  {text:?}\n  by hand {want:?}\n  model   {got:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(unmodelled, [""; 0]);
}

/// "accepts a quoted TZID, which can contain `:`, `;` or `,`."
#[test]
fn a_quoted_tzid_can_contain_separators() {
    // 12:00 at +14:00 is 22:00Z on the day before.
    let odd = "Test;East:1,2";
    let east = Zone::table(odd, 14 * 3_600, &[]);
    let text =
        format!("DTSTART;TZID=\"{odd}\":20240603T120000\nRDATE;TZID=\"{odd}\":20240604T120000");
    let plan = read(&text).unwrap().compile(&east, PRE_TRANSITION).unwrap();
    let starts = Source::from(plan).occurrences(LAST + 1).into_keys();
    let starts: Vec<_> = starts.map(shown).collect();
    assert_eq!(starts, ["20240602T220000Z", "20240603T220000Z"]);
}

#[test]
fn compared_refusals_are_refused() {
    let mut refused = 0;
    for (name, _, text, _, expect) in duration_cases::COMPARED {
        if expect.is_none() {
            let plan =
                read(text).and_then(|fragment| fragment.compile(&zone("UTC"), PRE_TRANSITION));
            assert_eq!(
                plan.map(|plan| plan.length()),
                Err(Fault::Invalid),
                "{name}"
            );
            refused += 1;
        }
    }
    assert_eq!(refused, 2);
}

#[test]
fn case_names_are_unique() {
    let groups = [
        duration_cases::PROFILE,
        duration_cases::ENDS,
        duration_cases::QUERIES,
        duration_cases::PERIODS,
        duration_cases::OUTSIDE,
        duration_cases::ACCEPTED,
    ];
    let mut names: Vec<&str> = groups.concat().iter().map(|case| case.name).collect();
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all);
}

#[test]
fn a_length_cannot_be_attached_to_a_set() {
    let hour = Length::new(0, 3_600);
    let plan = Plan::from_starts([0], &Zone::utc(), PRE_TRANSITION);
    let set = Source::Set(vec![(Side::Include, plan.into())]);
    assert_eq!(set.attach(hour).unwrap_err(), Fault::Invalid);
}

/// "A plan that already has a length, written or attached, refuses another",
/// before any look at the new one.
#[test]
fn a_second_length_is_refused() {
    for second in [Length::new(0, 3_600), Length::new(0, LONGEST + 1)] {
        let plan = Plan::from_starts([0], &Zone::utc(), PRE_TRANSITION);
        let plan = plan.attach(Length::new(0, 60)).unwrap();
        assert_eq!(plan.attach(second).unwrap_err(), Fault::Invalid);
    }
}

/// Outcomes that the profile left open until it had "When a member of a set fails".
#[test]
fn outcomes_that_were_open() {
    let zone = zone("America/New_York");
    let strict = duration_cases::READING_POLICY;
    let daily = || -> Source {
        let text = "DTSTART;TZID=America/New_York:20240308T023000\nRRULE:FREQ=DAILY";
        let plan = read(text).unwrap().compile(&zone, strict);
        plan.unwrap().into()
    };
    let at = instant("20240310T070000Z");
    let window = Window::whole(at, at + 1);
    let set = |side| Source::Set(vec![(side, daily())]);
    let missing = Answer::Fails(Fault::MissingTime);
    // "If none has it and one fails, the set fails."
    let one: Source = Plan::from_starts([at], &Zone::utc(), PRE_TRANSITION).into();
    let nested = Source::Set(vec![
        (Side::Include, one),
        (Side::Exclude, set(Side::Include)),
    ]);
    assert_eq!(nested.query(window, None, 9), missing);
    // "If an included member fails, the set fails."
    assert_eq!(set(Side::Include).end_of(at), Err(missing.clone()));
    // An included set is read like any member.
    let nested = Source::Set(vec![(Side::Include, set(Side::Include))]);
    assert_eq!(nested.query(window, None, 9), missing);
}

const STRICT: Policy = Policy {
    gap: Gap::Reject,
    fold: Fold::Reject,
};

fn strict(text: &str, zone: &Zone) -> Source {
    read(text).unwrap().compile(zone, STRICT).unwrap().into()
}

/// "The instants from where step 1 begins up to but not including the last
/// start that step 2 tests, the lookahead counted", and for `matches`
/// "the cutoff is t if t is a start of that plan". New York is at -05:00 until 07:00Z on March 10
/// and then at -04:00. The missing 02:15 is 06:15Z at the later offset and 07:15Z
/// at the earlier one, and 01:15 is a start at 06:15Z.
#[test]
fn a_rejected_label_at_the_cutoff_does_not_fail() {
    let zone = zone("America/New_York");
    let text = "DTSTART;TZID=America/New_York:20240308T001500\n\
                DURATION:PT30M\nRRULE:FREQ=HOURLY";
    let missing = Answer::Fails(Fault::MissingTime);
    let [five, six] = ["20240310T051500Z", "20240310T061500Z"].map(instant);
    let half = 1_800;
    let page = |items: &[(i64, i64)], more| {
        let items = items.to_vec();
        Answer::Page(Page { items, more })
    };
    let window = Window::whole(five, six + 2 * 3_600);

    let plan = strict(text, &zone);
    assert_eq!(plan.end_of(six), Ok(Some(six + half)));
    // Inside the span and no start.
    assert_eq!(plan.end_of(six + 1), Err(missing.clone()));
    // An excluded start is none, so the window of `matches` is one second long.
    let without = format!("{text}\nEXDATE;TZID=America/New_York:20240310T011500");
    assert_eq!(strict(&without, &zone).end_of(six), Err(missing.clone()));

    // A set of one plan answers as the plan does, but for the last window.
    for source in [
        plan,
        Source::Set(vec![(Side::Include, strict(text, &zone))]),
    ] {
        // The lookahead is 06:15Z.
        let first = page(&[(five, five + half)], Some(five));
        assert_eq!(source.query(window, None, 1), first);
        // The lookahead is 07:15Z, after a cursor or with a larger page.
        assert_eq!(source.query(window, None, 2), missing);
        assert_eq!(source.query(window, Some(five), 1), missing);
        assert_eq!(source.query(window, Some(six), 1), missing);
        // Without a lookahead the search goes to b.
        let short = |to| Window::whole(five, to);
        assert_eq!(
            source.query(short(six), None, 9),
            page(&[(five, five + half)], None)
        );
        // 06:15Z is a start in the last second of the window.
        let last = source.query(short(six + 1), None, 9);
        match source {
            Source::Plan(_) => assert_eq!(last, missing),
            // "A set asks each member again from the instant after each start it
            // finds", and "a query from a lower bound at or after the end of its
            // window searches nothing and fails on nothing".
            _ => assert_eq!(last, page(&[(five, five + half), (six, six + half)], None)),
        }
    }

    // "An excluded member fails when `matches` fails at a start that the merge
    // tests." It does not fail at 06:15Z, and it excludes that start.
    let one = Plan::from_starts([six], &Zone::utc(), PRE_TRANSITION).into();
    let set = Source::Set(vec![
        (Side::Include, one),
        (Side::Exclude, strict(text, &zone)),
    ]);
    assert_eq!(set.query(window, None, 9), page(&[], None));
    // "A set asks each member": without its own start there the excluded one
    // fails, although the other member starts at 06:15Z.
    let one = Plan::from_starts([six], &Zone::utc(), PRE_TRANSITION).into();
    let excluded = strict(&without, &zone);
    let set = Source::Set(vec![(Side::Include, one), (Side::Exclude, excluded)]);
    assert_eq!(set.query(window, None, 9), missing);
}

/// "A set asks each member again from the instant after each start it finds, with
/// the cutoff of that member query, so a set fails only where one of those member
/// queries fails." The missing 02:15 of the test above again, from 06:15Z to 07:15Z.
#[test]
fn a_member_is_asked_again_after_each_start() {
    let zone = zone("America/New_York");
    let hourly = |rest: &str| {
        let start = "DTSTART;TZID=America/New_York:20240308T001500";
        strict(&format!("{start}\nRRULE:FREQ=HOURLY{rest}"), &zone)
    };
    let missing = Answer::Fails(Fault::MissingTime);
    let six = instant("20240310T061500Z");
    let page = |items: &[i64]| {
        let items = items.iter().map(|&s| (s, s)).collect();
        Answer::Page(Page { items, more: None })
    };
    let set = |members: Vec<Source>| {
        Source::Set(members.into_iter().map(|m| (Side::Include, m)).collect())
    };
    let ask = |source: &Source, from, to| source.query(Window::whole(from, to), None, 9);

    // From 06:15:01Z nothing is left before 06:15:01Z. Before 06:15:02Z one second
    // is, which the label reaches.
    for source in [set(vec![hourly("")]), set(vec![set(vec![hourly("")])])] {
        assert_eq!(ask(&source, six, six + 1), page(&[six]));
        assert_eq!(ask(&source, six, six + 2), missing);
        // A query that begins after 06:15Z finds no start and goes to b.
        assert_eq!(ask(&source, six + 1, six + 2), missing);
    }
    assert_eq!(ask(&hourly(""), six, six + 1), missing);
    // "A counted rule fails every query whose cutoff is after the first projection":
    // the only cutoff is 06:15Z itself.
    let counted = set(vec![hourly(";COUNT=100")]);
    assert_eq!(ask(&counted, six, six + 1), page(&[six]));
    assert_eq!(ask(&counted, six, six + 2), missing);

    // A member that does not have the start is searched up to b, also when another
    // member has it. 01:15 is excluded from the second one.
    let without = strict(
        "DTSTART;TZID=America/New_York:20240308T001500\nRRULE:FREQ=HOURLY\n\
         EXDATE;TZID=America/New_York:20240310T011500",
        &zone,
    );
    let two = set(vec![hourly(""), without]);
    assert_eq!(ask(&two, six, six + 1), missing);
}

/// "An UNTIL before the start is no fault. The rule then gives nothing and DTSTART [...]
/// does not occur either."
#[test]
fn an_until_before_the_start_gives_nothing() {
    let count = |start: &str, until: &str| {
        let text = format!("DTSTART{start}\nRRULE:FREQ=DAILY;UNTIL={until}");
        let zone = match start.ends_with('Z') {
            true => Zone::utc(),
            false => zone("America/New_York"),
        };
        let plan = read(&text).unwrap().compile(&zone, STRICT).unwrap();
        Source::from(plan).occurrences(LAST + 1).len()
    };
    // The day before, and the second before the start.
    assert_eq!(count(":20240603T160000Z", "20240602T160000Z"), 0);
    assert_eq!(count(":20240603T160000Z", "20240603T155959Z"), 0);
    assert_eq!(count(":20240603T160000Z", "20240603T160000Z"), 1);
    assert_eq!(count(":20240603T120000", "20240603T115959"), 0);
    assert_eq!(count(":20240603T120000", "20240603T120000"), 1);
    assert_eq!(count(";VALUE=DATE:20240603", "20240602"), 0);
    assert_eq!(count(";VALUE=DATE:20240603", "20240603"), 1);
}

/// An UNTIL near a start with a TZID limits the instants that the policy selects, as for
/// every other label.
#[test]
fn an_until_beside_a_zoned_start() {
    let zone = zone("America/New_York");
    let starts = |start: &str, until: &str, gap, fold| {
        let start = format!("DTSTART;TZID=America/New_York:{start}");
        let text = format!("{start}\nRRULE:FREQ=DAILY;UNTIL={until}");
        let plan = read(&text).unwrap().compile(&zone, Policy { gap, fold })?;
        let starts = Source::from(plan).occurrences(LAST + 1);
        Ok(starts.into_keys().map(shown).collect::<Vec<_>>())
    };
    let one = |start: &str| Ok(vec![start.to_string()]);
    let nothing = Ok(vec![]);

    // 12:00 EDT is 16:00Z.
    let noon = |until| starts("20240603T120000", until, Gap::Forward, Fold::Earlier);
    assert_eq!(noon("20240603T155959Z"), nothing);
    assert_eq!(noon("20240603T160000Z"), one("20240603T160000Z"));

    // The missing 02:30 is 07:30Z forward, 06:30Z backward and 07:00Z at the change.
    let gap = |until, gap| starts("20240310T023000", until, gap, Fold::Earlier);
    let seven = "20240310T070000Z";
    assert_eq!(gap(seven, Gap::Forward), nothing);
    assert_eq!(gap(seven, Gap::Backward), one("20240310T063000Z"));
    assert_eq!(gap(seven, Gap::Boundary), one(seven));
    assert_eq!(gap(seven, Gap::Skip), Ok(vec![]));
    assert_eq!(gap("20240301T000000Z", Gap::Skip), Ok(vec![]));
    assert_eq!(gap(seven, Gap::Reject), Err(Fault::MissingTime));

    // The repeated 01:30 is 05:30Z and 06:30Z.
    let fold = |fold| starts("20241103T013000", "20241103T060000Z", Gap::Forward, fold);
    assert_eq!(fold(Fold::Earlier), one("20241103T053000Z"));
    assert_eq!(fold(Fold::Both), one("20241103T053000Z"));
    assert_eq!(fold(Fold::Later), nothing);
    assert_eq!(fold(Fold::Skip), Ok(vec![]));
}

/// "Every other fault stays: those of the length, and a start that the rule does not
/// generate, which is `Unsynchronized` whatever the UNTIL."
#[test]
fn faults_beside_an_until_before_the_start() {
    let zone = zone("America/New_York");
    let fault = |text: &str| {
        let text = text
            .replace('@', ";TZID=America/New_York:")
            .replace(' ', "\n");
        let zone = match text.contains("TZID") {
            true => &zone,
            false => &Zone::utc(),
        };
        read(&text)?.compile(zone, STRICT).map(|_| ())
    };
    let utc = "DTSTART:20240309T120000Z RRULE:FREQ=DAILY;UNTIL=20240308T120000Z";
    let zoned = "DTSTART@20240309T120000 RRULE:FREQ=DAILY;UNTIL=20240308T120000Z";
    // 02:30 on March 10 is missing.
    let period = "RDATE;VALUE=PERIOD@20240309T130000/20240310T023000";
    for (text, want) in [
        (utc.to_string(), Ok(())),
        (format!("{utc};BYHOUR=13"), Err(Fault::Unsynchronized)),
        (format!("{utc} DURATION:P99999999D"), Err(Fault::OutOfRange)),
        (format!("{utc} DTEND:20240308T120000Z"), Err(Fault::Invalid)),
        (zoned.to_string(), Ok(())),
        (format!("{zoned};BYHOUR=13"), Err(Fault::Unsynchronized)),
        (
            format!("{zoned} EXDATE@20240310T023000"),
            Err(Fault::MissingTime),
        ),
        (
            format!("{zoned} RDATE@20240310T023000"),
            Err(Fault::MissingTime),
        ),
        (
            format!("{zoned} DTEND@20240310T023000"),
            Err(Fault::MissingTime),
        ),
        (format!("{zoned} {period}"), Err(Fault::MissingTime)),
    ] {
        assert_eq!(fault(&text), want, "{text}");
    }
}

/// "One `;` at the end of the value is ignored." "A second one [...] leaves an empty part
/// and is refused, and so are an empty value and `;` alone."
#[test]
fn a_semicolon_at_the_end_of_a_rule() {
    let read = |rule: &str| read(&format!("DTSTART:20240603T160000Z\nRRULE:{rule}")).err();
    assert_eq!(read("FREQ=DAILY;"), None);
    for rule in [
        "FREQ=DAILY;;",
        ";FREQ=DAILY",
        "FREQ=DAILY;;COUNT=2",
        "",
        ";",
    ] {
        assert_eq!(read(rule), Some(Fault::Invalid), "{rule:?}");
    }
}

/// "The alternative is `Invalid(UntilType)`. It stays for an UNTIL in UTC on a DATE or
/// floating start [...] and for a DATE on a start with a time".
#[test]
fn an_until_of_another_type() {
    let read = |start: &str, until: &str| {
        let text = format!("DTSTART{start}\nRRULE:FREQ=DAILY;UNTIL={until}");
        read(&text).err()
    };
    let date = ";VALUE=DATE:20240603";
    assert_eq!(read(date, "20240604T120000"), None);
    assert_eq!(read(date, "20240604t120000"), None);
    for (start, until) in [
        (date, "20240604T120000Z"),
        (":20240603T120000", "20240604T120000Z"),
        (":20240603T120000", "20240604"),
        (":20240603T160000Z", "20240604"),
        (":20240603T160000Z", "20240604T120000"),
        (";TZID=America/New_York:20240603T120000", "20240604"),
    ] {
        let fault = read(start, until);
        assert!(
            matches!(fault, Some(Fault::Invalid | Fault::NotModelled)),
            "{start} {until}: {fault:?}"
        );
    }
}

/// The missing 02:15 of the test above, from 06:15Z to 07:15Z, and starts after it.
#[test]
fn a_rejected_label_before_the_cutoff_fails() {
    let zone = zone("America/New_York");
    let hourly = |start: &str, rest: &str| {
        let start = format!("DTSTART;TZID=America/New_York:{start}");
        strict(
            &format!("{start}\nDURATION:PT30M\nRRULE:FREQ=HOURLY{rest}"),
            &zone,
        )
    };
    let missing = Err(Answer::Fails(Fault::MissingTime));
    let [six, seven, eight] =
        ["20240310T061500Z", "20240310T071500Z", "20240310T081500Z"].map(instant);
    let half = 1_800;

    // "A rejected label whose first projection is before the cutoff and whose
    // last projection is at or after the lower bound still fails the query."
    // 03:15 EDT is a start at 07:15Z, the last projection. 08:15Z is after it.
    let plan = hourly("20240308T001500", "");
    assert_eq!(plan.end_of(seven), missing);
    assert_eq!(plan.end_of(eight), Ok(Some(eight + half)));

    // "A counted rule fails every query whose cutoff is after the first
    // projection of a rejected label that its count reaches."
    let counted = hourly("20240308T001500", ";COUNT=100");
    assert_eq!(counted.end_of(six), Ok(Some(six + half)));
    assert_eq!(counted.end_of(eight), missing);
    // 00:15 and 01:15 use up a count of two, and 02:15 is the third label.
    let reached = hourly("20240310T001500", ";COUNT=3");
    assert_eq!(reached.end_of(eight), missing);
    let short = hourly("20240310T001500", ";COUNT=2");
    assert_eq!(short.end_of(six), Ok(Some(six + half)));
    assert_eq!(short.end_of(seven), Ok(None));
}

/// "The page fails with the DST error if the rule below gives one before that
/// start, and with `OutOfRange` otherwise." The gap above, on the last day. The
/// event at 05:15Z ends at 23:15Z and the one at 06:15Z after the last second.
#[test]
fn an_end_out_of_range_comes_before_a_label_at_its_start() {
    let change = instant("99991231T070000Z");
    let zone = Zone::table("Test/Late", -18_000, &[(change, -14_400)]);
    let text = "DTSTART;TZID=Test/Late:99991230T001500\nDURATION:PT18H\nRRULE:FREQ=HOURLY";
    let source = strict(text, &zone);
    let after = Some(instant("99991231T050000Z"));
    let window = Window::whole(instant("99991231T050000Z"), instant("99991231T080000Z"));
    let answer = source.query(window, after, 5);
    assert_eq!(answer, Answer::Fails(Fault::OutOfRange));
    let start = instant("99991231T051500Z");
    let page = Page {
        items: vec![(start, start + 18 * 3_600)],
        more: Some(start),
    };
    assert_eq!(source.query(window, after, 1), Answer::Page(page));
}

/// "For DATE, validate clock selectors and ignore them, including BYSECOND=60."
/// "A malformed list still fails."
#[test]
fn clock_selectors_of_a_date_are_ignored() {
    let days = |rule: &str| {
        let text = format!("DTSTART;VALUE=DATE:20240102\nRRULE:FREQ=DAILY;COUNT=2{rule}");
        let plan = read(&text)?.compile(&Zone::utc(), PRE_TRANSITION)?;
        Ok(Source::from(plan).occurrences(LAST + 1))
    };
    let first = instant("20240102T000000Z");
    let two = BTreeMap::from([(first, first + DAY), (first + DAY, first + 2 * DAY)]);
    for rule in [
        "",
        ";BYHOUR=9",
        ";BYHOUR=0,23;BYMINUTE=59",
        ";BYSECOND=60",
        ";BYHOUR=09;BYMINUTE=5;BYSECOND=0,60;BYMONTH=1",
    ] {
        assert_eq!(days(rule), Ok(two.clone()), "{rule}");
    }
    for rule in [
        ";BYHOUR=24",
        ";BYHOUR=",
        ";BYHOUR=9,",
        ";BYHOUR=+9",
        ";BYHOUR=009",
        ";BYMINUTE=60",
        ";BYSECOND=61",
        ";BYSECOND=x",
    ] {
        assert_eq!(days(rule), Err(Fault::Invalid), "{rule}");
    }
    // "Subdaily DATE rules, BYSETPOS left without a selector after discarding
    // DATE clocks [...] remain outside the accepted domain."
    assert_eq!(days(";BYHOUR=9;BYSETPOS=1"), Err(Fault::NotModelled));
    let hourly = "DTSTART;VALUE=DATE:20240102\nRRULE:FREQ=HOURLY;BYHOUR=9";
    assert_eq!(read(hourly).unwrap_err(), Fault::NotModelled);
    // A timed start keeps the selector: midnight is no instance.
    let timed = "DTSTART:20240102T000000Z\nRRULE:FREQ=DAILY;BYHOUR=9";
    assert_eq!(read(timed).unwrap_err(), Fault::Unsynchronized);
}

/// "Empty input denotes the empty set." "Only the empty string is the empty
/// schedule. Blank lines alone are an error". It names no zone.
#[test]
fn the_empty_string_is_the_empty_schedule() {
    let start = instant("20240102T000000Z");
    for name in ["UTC", "America/New_York"] {
        let plan = read("").unwrap().compile(&zone(name), STRICT).unwrap();
        assert_eq!(plan.length(), Length::default());
        let source = Source::from(plan);
        assert_eq!(source.occurrences(LAST + 1), BTreeMap::new());
        assert_eq!(source.end_of(start), Ok(None));
        let nothing = Page {
            items: vec![],
            more: None,
        };
        let window = Window::whole(FIRST, LAST);
        assert_eq!(source.query(window, None, 1), Answer::Page(nothing));
    }
    for blank in ["\n", "\r\n", "\n\n"] {
        assert!(read(blank).is_err(), "{blank:?}");
    }
}

/// A member of a set can be a set. Its start comes with the end it reports.
#[test]
fn nested_sets() {
    let listed = |starts: &[i64], seconds| -> Source {
        let plan = Plan::from_starts(starts.iter().copied(), &Zone::utc(), PRE_TRANSITION);
        plan.attach(Length::new(0, seconds)).unwrap().into()
    };
    // The inner set holds 0 with the later end 20, and not 100.
    let inner = Source::Set(vec![
        (Side::Include, listed(&[0, 100], 10)),
        (Side::Include, listed(&[0], 20)),
        (Side::Exclude, listed(&[100], 1)),
    ]);
    let outer = Source::Set(vec![
        (Side::Include, inner),
        (Side::Include, listed(&[0, 100], 15)),
    ]);
    let all: Vec<_> = outer.occurrences(LAST + 1).into_iter().collect();
    assert_eq!(all, [(0, 20), (100, 115)]);
}

/// "Search and work": the number of starts that are read in vain.
#[test]
fn rejected_starts_by_hand() {
    let search = |zone: &Zone, length, at: i64| {
        let starts = at - 200_000..at + 1;
        let plan = Plan::from_starts(starts, zone, PRE_TRANSITION);
        let plan = plan.attach(length).unwrap();
        plan.query(Window::whole(at, at + 1), None, 100_000 - 40_000)
            .1
            .unwrap()
    };
    let new_york = zone("America/New_York");
    // One day of 23 h. The search begins at a − 25 h + 1 s and every start
    // through a − 23 h has ended: 7,200 starts, the profile's number.
    let noon = instant("20240310T120000Z");
    let found = search(&new_york, Length::new(1, 0), noon);
    assert_eq!(found.lower, noon - 25 * 3_600 + 1);
    assert_eq!(found.rejected, 7_200);
    // Far from a change the starts through a − 24 h have ended.
    let quiet = instant("20240320T120000Z");
    assert_eq!(search(&new_york, Length::new(1, 0), quiet).rejected, 3_600);
    // V is 0 for an exact length and in UTC. The search reads the lookahead
    // and nothing in vain.
    for (zone, length) in [
        (&new_york, Length::new(0, DAY)),
        (&Zone::utc(), Length::new(1, 0)),
    ] {
        let found = search(zone, length, noon);
        assert_eq!((found.lower, found.rejected), (noon - DAY + 1, 0));
        assert_eq!(found.tested, 60_001);
    }
}

/// The spreads that the profile states, and the offsets behind the cases.
#[test]
fn zones_by_hand() {
    assert_eq!(zone("America/New_York").spread(), 3_600);
    // −11:30 to +14:00.
    assert_eq!(zone("Pacific/Apia").spread(), 91_800);
    for (name, at, before, after) in [
        ("America/New_York", "20240310T070000Z", -18_000, -14_400),
        ("America/New_York", "20241103T060000Z", -14_400, -18_000),
        ("America/New_York", "18831118T170000Z", -17_762, -18_000),
        ("Europe/London", "20240331T010000Z", 0, 3_600),
        ("Europe/London", "20241027T010000Z", 3_600, 0),
        ("Australia/Lord_Howe", "20240406T150000Z", 39_600, 37_800),
        ("Australia/Lord_Howe", "20241005T153000Z", 37_800, 39_600),
        ("America/Havana", "20240310T050000Z", -18_000, -14_400),
        ("America/Havana", "20241103T050000Z", -14_400, -18_000),
        ("America/Sao_Paulo", "20180218T020000Z", -7_200, -10_800),
        ("America/Sao_Paulo", "20181104T030000Z", -10_800, -7_200),
        ("Asia/Pyongyang", "20150814T150000Z", 32_400, 30_600),
        ("Asia/Pyongyang", "20180504T150000Z", 30_600, 32_400),
        ("Pacific/Apia", "20111230T100000Z", -36_000, 50_400),
        ("Pacific/Kwajalein", "19690930T130000Z", 39_600, -43_200),
        ("Pacific/Kwajalein", "19930821T120000Z", -43_200, 43_200),
        ("America/Juneau", "18671019T003113Z", 54_139, -32_261),
    ] {
        let change = (instant(at), before, after);
        assert!(zone(name).changes().contains(&change), "{name} {at}");
    }
}

// ---------------------------------------------------------------- outside

/// jiff adds days on the wall clock and then elapsed time, and sends a missing
/// or repeated label to the instants of §3.3.5. That is `end` for a timed start
/// under PRE_TRANSITION. It is a comparison with other people's reading of RFC
/// 5545, which jiff cites, and with their reader of the same zone data.
#[test]
fn ends_agree_with_jiff() {
    // Every 25th bundled zone, and those with unusual changes.
    let sample = jiff_tzdb::available().step_by(25);
    let names = sample.chain(duration_zones());
    let from = instant("18000101T000000Z");
    let to = instant("21000101T000000Z");
    let mut compared = 0;
    for name in names {
        let ours = zone(name);
        let (canonical, bytes) = jiff_tzdb::get(name).unwrap();
        let theirs = jiff::tz::TimeZone::tzif(canonical, bytes).unwrap();
        for (at, before, after) in ours.changes() {
            if !(from..to).contains(&at) {
                continue;
            }
            // The labels at both edges of the gap or overlap, one second beside
            // them and in the middle, shown one or two days earlier or later.
            let middle = (before + after) / 2;
            for edge in [before - 1, before, middle, after - 1, after, after + 1] {
                for days in [0, 1, 2, 7] {
                    let s = at + edge - before - days * DAY;
                    let start = jiff::Timestamp::from_second(s).unwrap();
                    let start = start.to_zoned_datetime(theirs.clone());
                    for seconds in [0, 7_199] {
                        let length = Length::new(days, seconds);
                        if length == Length::default() {
                            continue;
                        }
                        let span = jiff::Span::new().days(days).seconds(seconds);
                        let end = start.checked_add(span).unwrap().timestamp().as_second();
                        let plan = Plan::from_starts([s], &ours, PRE_TRANSITION);
                        let own = plan.attach(length).unwrap().end(s);
                        assert_eq!(own, end, "{name} {} {length:?}", shown(s));
                        compared += 1;
                    }
                }
            }
        }
    }
    assert!(compared > 100_000, "{compared}");
}

/// Runs the cases that others can read through one of the programs in
/// `comparisons/ends`, and pins every difference. The hand-derived value is the
/// expected one. `comparisons/ends/README.md` explains each difference.
#[test]
#[ignore = "requires a program of design/comparisons/ends, see mise.toml"]
fn compare_implementations() {
    let command = std::env::var("OCCURA_ENDS").expect("OCCURA_ENDS holds a command");
    let mut wanted = Vec::new();
    let mut input = String::new();
    let mut ask = |name: String, member: &Member, window: Window, expect: &[(&str, &str)]| {
        let Input::Text(text) = member.input else {
            return;
        };
        let zone = zone(member.zone);
        // An occurrence of a DATE event is named by its dates.
        let one = |text: &str| match member_is_date(member) {
            true => {
                let t = instant(text);
                format!("D{}", &shown(t + zone.offset(t))[..8])
            }
            false => instant(text).to_string(),
        };
        let pairs = expect.iter().map(|(s, e)| format!("{} {}", one(s), one(e)));
        wanted.push((name, pairs.collect::<Vec<_>>().join(",")));
        let (from, to) = (window.from.floor(), window.to.floor());
        let body = text.trim_end().replace('\n', "\\n");
        input += &format!("{from} {to}|{body}\n");
    };
    let tables = [
        duration_cases::PROFILE,
        duration_cases::ENDS,
        duration_cases::QUERIES,
        duration_cases::OUTSIDE,
    ];
    for case in tables.concat() {
        let [member] = case.members else { continue };
        let Input::Text(text) = member.input else {
            continue;
        };
        let default = matches!(
            (member.policy.gap, member.policy.fold),
            (Gap::Forward, Fold::Earlier)
        );
        let date = member_is_date(member);
        let floating = text.starts_with("DTSTART:") && !text.contains('Z');
        // Real zones, one policy, years that every program and its data cover.
        if !default || floating || member.zone.starts_with("Test/") || !text.contains(":20") {
            continue;
        }
        match (case.ask, case.expect) {
            (Ask::All, Expect::Ends(all)) => {
                let first = instant(all[0].0) - 9 * DAY;
                let last = instant(all.last().unwrap().1) + 9 * DAY;
                ask(case.name.into(), member, Window::whole(first, last), all);
            }
            (Ask::Window(from, to, _, None), Expect::Page(page, None))
                if !date && !from.contains('.') && !to.contains('.') =>
            {
                let window = Window {
                    from: bound(from),
                    to: bound(to),
                };
                ask(case.name.into(), member, window, page);
            }
            _ => {}
        }
    }
    let hour = "DTSTART:20240102T090000Z\nDURATION:PT1H";
    for (from, to, long, zero) in duration_cases::WINDOWS {
        if from.contains('.') || to.contains('.') {
            continue;
        }
        let start = "20240102T090000Z";
        for (text, meets, end) in [
            (hour, long, "20240102T100000Z"),
            ("DTSTART:20240102T090000Z", zero, start),
        ] {
            let member = Member {
                included: true,
                input: Input::Text(text),
                zone: "UTC",
                policy: PRE_TRANSITION,
            };
            let expect = [(start, end)];
            let kind = if text == hour { "hour" } else { "zero" };
            let name = format!("{kind} {} to {}", &from[9..15], &to[9..15]);
            let window = Window {
                from: bound(from),
                to: bound(to),
            };
            ask(name, &member, window, &expect[..usize::from(meets)]);
        }
    }

    let pairs = |expect: &[(&str, &str)]| {
        let pair = |(s, e): &(&str, &str)| format!("{} {}", instant(s), instant(e));
        expect.iter().map(pair).collect::<Vec<_>>().join(",")
    };
    let line = |case: &duration_cases::Compared| {
        let [from, to] = case.3.map(instant);
        format!("{from} {to}|{}\n", case.2.replace('\n', "\\n"))
    };
    for case in duration_cases::COMPARED {
        input += &line(case);
        let expect = case.4.map_or("!Refused".into(), pairs);
        wanted.push((case.0.into(), expect));
    }
    let hand = wanted.len();
    assert!(hand > 60, "{hand}");
    sweep(&command, |body, window, expect| {
        let (from, to) = (window.from.floor(), window.to.floor());
        input += &format!("{from} {to}|{}\n", body.replace('\n', "\\n"));
        let pairs = expect.iter().map(|(s, e)| format!("{s} {e}"));
        wanted.push((body.replace('\n', " "), pairs.collect::<Vec<_>>().join(",")));
    });

    let mut words = command.split('|');
    let mut child = std::process::Command::new(words.next().unwrap())
        .args(words)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        use std::io::Write;
        pipe.write_all(input.as_bytes()).unwrap();
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(output.status.success());
    let output = String::from_utf8(output.stdout).unwrap();
    let (versions, output) = output.split_once('\n').unwrap();
    let theirs: Vec<&str> = output.lines().collect();
    assert_eq!(theirs.len(), wanted.len(), "{versions}");
    println!(
        "{versions}: {hand} hand-derived cases, {} in all",
        wanted.len()
    );
    let readable = |answer: &str| {
        let time = |word: &str| word.parse().map_or(word.to_string(), shown);
        let pair = |pair: &str| pair.split(' ').map(time).collect::<Vec<_>>().join("-");
        answer.split(',').map(pair).collect::<Vec<_>>().join(" ")
    };
    let differ: Vec<String> = wanted
        .iter()
        .zip(&theirs)
        .filter(|((_, wanted), theirs)| wanted != *theirs)
        .map(|((name, _), theirs)| format!("{name}: {}", readable(theirs)))
        .collect();
    let pinned = duration_cases::DIFFERENCES;
    let pinned = pinned.iter().find(|pinned| pinned.0 == versions);
    let pinned = pinned.unwrap_or_else(|| panic!("{versions}: not pinned:\n{}", differ.join("\n")));
    assert_eq!(differ, pinned.1, "{versions}");
}

/// Generated events with the model's answer. In UTC every program has to agree.
/// In a zone each one gets the events on which its pinned differences have no
/// influence: ical4j no days with hours, the others no start in a gap or an
/// overlap, and libical no window that begins within a longer day.
fn sweep(command: &str, mut ask: impl FnMut(&str, Window, &[(i64, i64)])) {
    let any_label = command.contains("Ends.java");
    let any_window = !command.contains("libical");
    let rules = [
        "",
        "\nRRULE:FREQ=DAILY;INTERVAL=2",
        "\nRRULE:FREQ=HOURLY;COUNT=300",
        "\nRRULE:FREQ=WEEKLY;COUNT=20",
        "\nRRULE:FREQ=MONTHLY",
    ];
    let days = ["", "\nDURATION:P1D", "\nDURATION:P2D", "\nDURATION:P1W"];
    let exact = ["\nDURATION:PT1H", "\nDURATION:PT24H", "\nDURATION:P1DT5H"];
    let mut long_answers = 0;
    let zones = [
        ("UTC", "20240229"),
        ("America/New_York", "20240301"),
        ("America/New_York", "20241025"),
        ("Europe/London", "20240322"),
        ("Europe/London", "20241018"),
        ("Australia/Lord_Howe", "20240329"),
        ("Australia/Lord_Howe", "20240927"),
        ("America/St_Johns", "20240301"),
        ("Asia/Kathmandu", "20240301"),
    ];
    for (name, date) in zones {
        let utc = name == "UTC";
        let zone = zone(name);
        for time in ["120000", "013000", "023000", "220000"] {
            for rule in rules {
                // The programs disagree about the starts of hourly rules at a
                // change, which is not the subject here.
                let hourly = rule.contains("HOURLY");
                if !utc && (hourly || !any_label && !["120000", "220000"].contains(&time)) {
                    continue;
                }
                let start = match utc {
                    true => format!("DTSTART:{date}T{time}Z"),
                    false => format!("DTSTART;TZID={name}:{date}T{time}"),
                };
                // ical4j has a pinned difference for days with hours.
                let more = if !utc && any_label { 2 } else { 3 };
                for length in days.iter().chain(&exact[..more]) {
                    let body = format!("{start}{length}{rule}");
                    let plan = read(&body).unwrap().compile(&zone, PRE_TRANSITION);
                    let source = Source::Plan(Box::new(plan.unwrap()));
                    let first = instant(&format!("{date}T000000Z"));
                    // No bound is a start or an end, which the window table
                    // tests. libical misses the 25th hour of a day in progress,
                    // which is pinned, so it gets no such window in a zone.
                    let inside = [(9 * DAY + 1_801, 4 * DAY), (15 * DAY + 77, 7_200)];
                    let inside = &inside[..if utc || any_window { 2 } else { 0 }];
                    for &(after, long) in [(-2 * DAY, 25 * DAY)].iter().chain(inside) {
                        let window = Window::whole(first + after, first + after + long);
                        let Answer::Page(page) = source.query(window, None, 1_000) else {
                            panic!("{body}");
                        };
                        long_answers += usize::from(page.items.len() > 2);
                        ask(&body, window, &page.items);
                    }
                }
            }
        }
    }
    assert!(long_answers > 100, "{long_answers}");
}

fn member_is_date(member: &Member) -> bool {
    matches!(member.input, Input::Text(text) if text.contains("VALUE=DATE:"))
}

fn duration_zones() -> impl Iterator<Item = &'static str> {
    let names = NEAR.iter().map(|near| near.0);
    names.filter(|name| *name != "UTC" && !name.starts_with("Test/"))
}

// ---------------------------------------------------------------- generated

/// A generated plan, as text that the evaluator can read too.
#[derive(Clone, Debug)]
struct Generated {
    text: String,
    zone: &'static str,
    policy: Policy,
    /// An offset change close to the occurrences, or the start.
    near: i64,
}

impl Generated {
    fn source(&self) -> Result<Source, Fault> {
        let fragment = read(&self.text)?;
        Ok(fragment.compile(&zone(self.zone), self.policy)?.into())
    }
}

/// UTC first, so that a failure shrinks towards it.
const NEAR: [(&str, &str); 16] = [
    ("UTC", "20240310T070000Z"),
    ("America/New_York", "20240310T070000Z"),
    ("America/New_York", "20241103T060000Z"),
    ("Australia/Lord_Howe", "20240406T150000Z"),
    ("Australia/Lord_Howe", "20241005T153000Z"),
    ("America/Havana", "20240310T050000Z"),
    ("America/Havana", "20241103T050000Z"),
    ("America/Sao_Paulo", "20181104T030000Z"),
    ("Asia/Pyongyang", "20150814T150000Z"),
    ("Pacific/Apia", "20111230T100000Z"),
    ("Pacific/Kwajalein", "19690930T130000Z"),
    ("America/Juneau", "18671019T003113Z"),
    ("Test/Forward40", "20240110T000000Z"),
    ("Test/Back40", "20240110T000000Z"),
    ("America/New_York", "99991231T000000Z"),
    ("Asia/Tokyo", "00010104T000000Z"),
];

fn gaps() -> impl Strategy<Value = Gap> {
    use Gap::*;
    prop::sample::select(vec![Forward, Backward, Boundary, Skip, Reject])
}

fn folds() -> impl Strategy<Value = Fold> {
    use Fold::*;
    prop::sample::select(vec![Earlier, Later, Both, Skip, Reject])
}

#[derive(Clone, Copy, Debug)]
enum Form {
    Utc,
    Zoned,
    Floating,
    Date,
}

fn generated() -> impl Strategy<Value = Generated> {
    generated_near(prop::sample::select(NEAR.to_vec()), 1)
}

/// Three schedules around one change, often with equal starts.
fn neighbours() -> impl Strategy<Value = [Generated; 3]> {
    prop::sample::select(NEAR.to_vec()).prop_flat_map(|change| {
        let one = || generated_near(Just(change), 24);
        [one(), one(), one()]
    })
}

/// A schedule that starts up to four days before a change, on a multiple of
/// `step` quarter hours, with an end of each kind or none.
fn generated_near(
    change: impl Strategy<Value = (&'static str, &'static str)>,
    step: i64,
) -> impl Strategy<Value = Generated> {
    let rules = [
        "",
        "FREQ=DAILY",
        "FREQ=DAILY;COUNT=5",
        "FREQ=DAILY;INTERVAL=2",
        "FREQ=WEEKLY;COUNT=3",
        "FREQ=HOURLY;COUNT=300",
        "FREQ=HOURLY;COUNT=60",
        "FREQ=MINUTELY;INTERVAL=95",
    ];
    let minutes = |most: i64| 0..=most;
    let given = (0..3u8, 0..4i64, 0..=30i64);
    (
        change,
        (gaps(), folds()),
        prop::sample::select(vec![Form::Zoned, Form::Utc, Form::Floating, Form::Date]),
        minutes(4 * 96),
        prop::sample::select(rules.to_vec()),
        given,
        prop::option::of(minutes(4 * 96)),
        prop::option::of(0..4i64),
    )
        .prop_map(
            move |((name, at), (gap, fold), form, back, rule, end, added, removed)| {
                let near = instant(at);
                let (kind, days, quarters) = end;
                let form = match form {
                    Form::Zoned if name == "UTC" => Form::Utc,
                    form => form,
                };
                // A label on the quarter hour, near the change in local time.
                let first = near + zone(name).offset(near - 1) - back * 900;
                let first = first.div_euclid(step * 900) * step * 900;
                let label = |label: i64| {
                    let label = label.clamp(FIRST, LAST);
                    let text = shown(label);
                    match form {
                        Form::Utc => format!(":{text}"),
                        Form::Zoned => format!(";TZID={name}:{}", &text[..15]),
                        Form::Floating => format!(":{}", &text[..15]),
                        Form::Date => format!(";VALUE=DATE:{}", &text[..8]),
                    }
                };
                let date = matches!(form, Form::Date);
                let rule = match date && rule.contains("LY;INTERVAL=") && !rule.contains("DAILY") {
                    true => "FREQ=DAILY",
                    false if date && rule.contains("HOURLY") => "FREQ=DAILY;COUNT=5",
                    false => rule,
                };
                let mut lines = vec![format!("DTSTART{}", label(first))];
                let time = if date { 0 } else { quarters * 900 };
                match kind {
                    1 => lines.push(format!("DTEND{}", label(first + days * DAY + time))),
                    2 if days == 0 && time == 0 => {}
                    2 if date => lines.push(format!("DURATION:P{days}D")),
                    2 if days == 0 => lines.push(format!("DURATION:PT{time}S")),
                    2 => lines.push(format!("DURATION:P{days}DT{time}S")),
                    _ => {}
                }
                if !rule.is_empty() {
                    lines.push(format!("RRULE:{rule}"));
                }
                if let Some(added) = added {
                    lines.push(format!("RDATE{}", label(first + added * 900)));
                }
                if let Some(removed) = removed {
                    lines.push(format!("EXDATE{}", label(first + removed * DAY)));
                }
                Generated {
                    text: lines.join("\n"),
                    zone: if matches!(form, Form::Utc) {
                        "UTC"
                    } else {
                        name
                    },
                    policy: Policy { gap, fold },
                    near,
                }
            },
        )
}

/// A bound within five days of a change, on the quarter hour, a second beside
/// it or inside a second.
fn offsets() -> impl Strategy<Value = (i64, u32)> {
    let beside = prop::sample::select(vec![0, 0, 1, -1]);
    let nanos = prop::sample::select(vec![0, 0, 0, 1, 500_000_000, 999_999_999]);
    (-480..=480i64, beside, nanos)
        .prop_map(|(quarters, beside, nanos)| (quarters * 900 + beside, nanos))
}

fn bounded(near: i64, (seconds, nanos): (i64, u32)) -> Bounded {
    Bounded::at((near + seconds).clamp(FIRST, LAST), nanos)
}

fn window(near: i64, a: (i64, u32), b: (i64, u32)) -> Window {
    let (a, b) = (bounded(near, a), bounded(near, b));
    Window {
        from: a.min(b),
        to: a.max(b),
    }
}

/// The same cases in every run, unless `PROPTEST_RNG_SEED` is set.
fn config(cases: u32) -> ProptestConfig {
    let mut config = ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = cases;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        config.rng_seed = RngSeed::Fixed(0x55_2026_1224);
    }
    config
}

/// The occurrences that a query lists, over any number of pages.
fn paged(source: &Source, window: Window, items: usize) -> Result<Vec<(i64, i64)>, Fault> {
    paged_by(|after| source.filtered(window, after, items), items)
}

fn paged_by(query: impl Fn(Option<i64>) -> Answer, items: usize) -> Result<Vec<(i64, i64)>, Fault> {
    let mut all = Vec::new();
    let mut after = None;
    loop {
        match query(after) {
            Answer::Page(page) => {
                assert!(page.items.len() <= items);
                all.extend(page.items);
                match page.more {
                    Some(more) => assert_eq!(all.last().map(|item| item.0), Some(more)),
                    None => return Ok(all),
                }
                after = page.more;
            }
            Answer::Fails(fault) => return Err(fault),
            other => panic!("{other:?}"),
        }
    }
}

/// What the generators reach. Without this a property could pass by skipping
/// its cases. The seed is fixed.
#[test]
fn generators_reach_the_interesting_cases() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::new(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x55_2026_1224),
        ..ProptestConfig::default()
    });
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut see = |what, is: bool| *seen.entry(what).or_default() += usize::from(is);
    for _ in 0..800 {
        let cases = (generated(), offsets(), offsets(), neighbours());
        let tree = cases.new_tree(&mut runner).unwrap();
        let (g, a, b, three) = tree.current();
        let source = g.source();
        see("compiles", source.is_ok());
        if let Ok(source) = source {
            let window = window(g.near, a, b);
            let zone = zone(g.zone);
            let Source::Plan(plan) = &source else {
                unreachable!()
            };
            let length = plan.length();
            see("days", length.days > 0);
            let all = source.occurrences(window.to.ceil());
            let met = |s, e| window.meets(s, e);
            see("meets", all.iter().any(|(&s, &e)| met(s, e)));
            let before = |s| Bounded::at(s, 0) < window.from;
            see(
                "in progress",
                all.iter().any(|(&s, &e)| before(s) && met(s, e)),
            );
            see(
                "another exact length",
                all.iter().any(|(&s, &e)| e - s != length.nominal()),
            );
            see(
                "a change of more than a day",
                zone.changes().iter().any(|c| (c.2 - c.1).abs() > DAY),
            );
            let ends: Vec<_> = all.values().collect();
            see("ends out of order", !ends.is_sorted());
            see(
                "error policy",
                matches!(
                    source.query(window, None, 3),
                    Answer::Fails(Fault::MissingTime | Fault::RepeatedTime)
                ),
            );
            see(
                "end out of range",
                source.query(window, None, 3) == Answer::Fails(Fault::OutOfRange),
            );
        }
        if let [Ok(p), Ok(q), Ok(r)] = three.each_ref().map(Generated::source) {
            let until = three[0].near + 5 * DAY;
            let until = until.min(LAST);
            let (p, q, r) = (
                p.occurrences(until),
                q.occurrences(until),
                r.occurrences(until),
            );
            see(
                "one start, two ends",
                p.iter().any(|(s, e)| q.get(s).is_some_and(|x| x != e)),
            );
            see("excluded", p.keys().any(|s| r.contains_key(s)));
        }
    }
    println!("{seen:?}");
    for (what, times) in seen {
        assert!(times >= 3, "{what}: {times}");
    }
}

proptest! {
    // Each case reads many pages.
    #![proptest_config(config(100))]

    /// Pages of any size, read to the end, give the same items or the same fault,
    /// with the errors of a policy too. A set of one plan fails as the plan does.
    #[test]
    fn faults_do_not_depend_on_the_page(
        g in generated(), a in offsets(), b in offsets(), items in 2..9usize,
    ) {
        let (Ok(plan), Ok(member)) = (g.source(), g.source()) else { return Ok(()) };
        let window = window(g.near, a, b);
        let set = Source::Set(vec![(Side::Include, member)]);
        let joined = |source: &Source, items| {
            paged_by(|after| source.query(window, after, items), items)
        };
        let whole = joined(&plan, MOST_ITEMS);
        prop_assert_eq!(&joined(&plan, items), &whole);
        prop_assert_eq!(&joined(&set, items), &whole);
    }
}

proptest! {
    #![proptest_config(config(400))]

    /// The search from the lower bound of "Search and work" against a filter
    /// over every occurrence since DTSTART.
    #[test]
    fn search_equals_filter(
        g in generated(), a in offsets(), b in offsets(), items in 1..5usize,
        after in prop::option::of(offsets()),
    ) {
        let Ok(source) = g.source() else { return Ok(()) };
        let window = window(g.near, a, b);
        let after = after.map(|after| bounded(g.near, after).floor());
        let after = after.filter(|&after| Bounded::at(after, 0) < window.to);
        let Source::Plan(plan) = &source else { unreachable!() };
        let (answer, search) = plan.query(window, after, items);
        let wanted = source.filtered(window, after, items);
        match answer {
            // Only a label that an error policy rejects may differ.
            Answer::Fails(Fault::MissingTime) => prop_assert!(matches!(g.policy.gap, Gap::Reject)),
            Answer::Fails(Fault::RepeatedTime) => prop_assert!(matches!(g.policy.fold, Fold::Reject)),
            answer => prop_assert_eq!(answer, wanted),
        }
        if let Some(search) = search {
            let days = plan.length().days > 0;
            let spread = if days { zone(g.zone).spread() } else { 0 };
            prop_assert!(search.rejected as i64 <= 2 * spread);
        }
    }

    /// Two ways to write the test, and what it means for one second.
    #[test]
    fn rounded_bounds(a in offsets(), b in offsets(), s in offsets(), length in 0..200_000i64) {
        let (s, e) = (s.0, s.0 + length);
        let window = window(0, a, b);
        prop_assert_eq!(window.meets(s, e), window.meets_rounded(s, e));
        let second = Window::whole(a.0, a.0 + 1);
        prop_assert_eq!(second.meets(s, e), (s <= a.0 && a.0 < e) || s == a.0);
    }

    /// Pages of any size join to one large page, and an empty window is empty.
    #[test]
    fn pages_join(g in generated(), a in offsets(), b in offsets(), items in 1..5usize) {
        let Ok(source) = g.source() else { return Ok(()) };
        let window = window(g.near, a, b);
        prop_assert_eq!(paged(&source, window, items), paged(&source, window, MOST_ITEMS));
        let empty = Window { from: window.from, to: window.from };
        let nothing = Page { items: vec![], more: None };
        prop_assert_eq!(source.query(empty, None, items), Answer::Page(nothing));
    }

    /// The answer for [a, c) is the union of those for [a, b) and [b, c). Both
    /// hold an occurrence exactly if it starts before b and ends after it.
    #[test]
    fn adjacent_windows_join(g in generated(), a in offsets(), b in offsets(), c in offsets()) {
        let Ok(source) = g.source() else { return Ok(()) };
        let mut cuts = [a, b, c].map(|x| bounded(g.near, x));
        cuts.sort();
        let [a, b, c] = cuts;
        prop_assume!(a < b && b < c);
        let all = source.occurrences(c.ceil());
        let meeting = |from, to| {
            let window = Window { from, to };
            all.iter().map(|(&s, &e)| (s, e)).filter(move |&(s, e)| window.meets(s, e))
        };
        let (left, right): (Vec<_>, Vec<_>) = (meeting(a, b).collect(), meeting(b, c).collect());
        let mut joined = [left.clone(), right.clone()].concat();
        joined.sort_unstable();
        joined.dedup();
        prop_assert_eq!(joined, meeting(a, c).collect::<Vec<_>>());
        for hit in &left {
            let crosses = Bounded::at(hit.0, 0) < b && Bounded::at(hit.1, 0) > b;
            prop_assert_eq!(right.contains(hit), crosses);
        }
    }

    /// An end by its characterization instead of its formula: the clock shows
    /// the wanted label when the days are over, if any instant shows it.
    #[test]
    fn ends_read_the_clock(g in generated()) {
        let Ok(source) = g.source() else { return Ok(()) };
        let Source::Plan(plan) = &source else { unreachable!() };
        let zone = zone(g.zone);
        let reading = |t: i64| t + zone.offset(t);
        let Length { days, seconds } = plan.length();
        let until = (g.near + 6 * DAY).min(LAST - 4 * DAY);
        for (s, e) in source.occurrences(until) {
            let over = e - seconds;
            prop_assert!(over >= s);
            if days == 0 {
                prop_assert_eq!(over, s);
                continue;
            }
            prop_assert!((over - s - days * DAY).abs() <= zone.spread());
            if g.text.contains("VALUE=DATE") {
                // Midnight, unless it is missing or lies before the start.
                let whole = reading(over).rem_euclid(DAY) == 0;
                let beside = zone.changes().iter().any(|c| (c.0 - over).abs() <= 2 * DAY);
                prop_assert!(whole || beside);
                continue;
            }
            let label = reading(s) + days * DAY;
            // Every instant that shows the label, by trying each offset nearby.
            let mut showing: Vec<i64> = [zone.offset(label - 2 * DAY), zone.offset(label + 2 * DAY)]
                .map(|offset| label - offset)
                .into_iter()
                .filter(|&t| reading(t) == label)
                .collect();
            showing.sort_unstable();
            showing.dedup();
            match showing[..] {
                [only] => prop_assert_eq!(over, only.max(s)),
                [first, second] => {
                    let later = matches!(g.policy.fold, Fold::Later);
                    prop_assert_eq!(over, if later { second } else { first }.max(s));
                }
                [] => {
                    // The change jumps over the label.
                    let change = zone.changes().into_iter().find(|&(t, before, after)| {
                        (t + before..t + after).contains(&label)
                    });
                    let (t, before, after) = change.expect("a gap");
                    let wanted = match g.policy.gap {
                        Gap::Backward => label - after,
                        Gap::Boundary => t,
                        _ => label - before,
                    };
                    prop_assert_eq!(over, wanted.max(s));
                }
                _ => unreachable!("two offsets"),
            }
        }
    }

    /// In UTC, and for DATE everywhere, DTEND and DURATION of the same size
    /// agree. The starts never depend on either.
    #[test]
    fn dtend_equals_duration(g in generated(), days in 1..4i64) {
        let lines = g.text.lines();
        let bare = lines.filter(|l| !l.starts_with("DTEND") && !l.starts_with("DURATION"));
        let bare = bare.collect::<Vec<_>>().join("\n");
        let start = bare.lines().next().unwrap().replace("DTSTART", "DTEND");
        let (head, value) = start.rsplit_once(':').unwrap();
        let date = head.contains("VALUE=DATE");
        let text = if date { format!("{value}T000000Z") } else { value.to_string() };
        let moved = shown((instant(&text) + days * DAY).min(LAST));
        prop_assume!(instant(&moved) > instant(&text));
        let days = (instant(&moved) - instant(&text)) / DAY;
        prop_assume!(days > 0 && (instant(&moved) - instant(&text)) % DAY == 0);
        let moved = &moved[..value.len()];
        let all = |line: String| {
            let g = Generated { text: format!("{bare}\n{line}"), ..g.clone() };
            g.source().map(|source| source.occurrences(g.near + 6 * DAY))
        };
        let by_end = all(format!("{head}:{moved}"));
        let by_length = all(format!("DURATION:P{days}D"));
        if date || g.zone == "UTC" {
            prop_assert_eq!(&by_end, &by_length);
        }
        if let (Ok(a), Ok(b)) = (by_end, by_length) {
            prop_assert!(a.keys().eq(b.keys()));
        }
    }

    /// A set is the union of its members by start with the latest end, less the
    /// starts of the excluded one, whatever their order.
    #[test]
    fn sets_merge_by_start(
        three in neighbours(), a in offsets(), b in offsets(), items in 3..9usize,
    ) {
        let [Ok(p), Ok(q), Ok(r)] = three.each_ref().map(Generated::source) else { return Ok(()) };
        let window = window(three[0].near, a, b);
        let until = window.to.ceil();
        let mut wanted = p.occurrences(until);
        for (s, e) in q.occurrences(until) {
            let end = wanted.get(&s).map_or(e, |&other| e.max(other));
            wanted.insert(s, end);
        }
        let removed = r.occurrences(until);
        wanted.retain(|s, _| !removed.contains_key(s));
        let set = Source::Set(vec![(Side::Exclude, r), (Side::Include, q), (Side::Include, p)]);
        prop_assert_eq!(&set.occurrences(until), &wanted);
        let met: Vec<_> = wanted.into_iter().filter(|&(s, e)| window.meets(s, e)).collect();
        if met.iter().all(|hit| hit.1 <= LAST) {
            prop_assert_eq!(paged(&set, window, items), Ok(met));
        }
    }
}
