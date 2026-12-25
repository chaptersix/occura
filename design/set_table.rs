//! The form of the table of cases for a set with a member that fails,
//! `set_cases.rs`.
//!
//! This test evaluates no case and needs neither a model nor Occura. It checks that
//! the documents have the sentence of each case, that every sentence has a case, that
//! each case has several orders, and that inputs and answers are well formed. An
//! answer can pass and be wrong.
// Only a runner reads the side of a member, the budget and the truth value.
#[allow(dead_code)]
mod set_cases;

use chrono::NaiveDateTime;
use set_cases::*;
use std::collections::BTreeSet;

const ENGINE: &str = include_str!("../docs/engine.md");
const TEMPORAL_PLANS: &str = include_str!("../docs/temporal.md");
const HOST: &str = include_str!("../docs/host.md");

/// Files that are to run the cases and do not yet, with the package that adds that.
/// The package removes its entries. What a file cannot run stays here in words: the
/// evaluator has no series before package O4 of design/calendar.md.
const WAITING: [(&str, &str, &str); 4] = [
    ("durations.rs", include_str!("durations.rs"), "#156, models"),
    ("series.rs", include_str!("series.rs"), "#156, models"),
    ("temporal.rs", include_str!("temporal.rs"), "#156, models"),
    (
        "duration_evaluator.rs",
        include_str!("duration_evaluator.rs"),
        "#156, evaluator",
    ),
];

fn cases() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

fn ensure(holds: bool, fault: &str) -> Result<(), String> {
    holds.then_some(()).ok_or(fault.into())
}

/// Text with single spaces in place of line breaks.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn instant(text: &str) -> Result<NaiveDateTime, String> {
    NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ")
        .ok()
        .filter(|_| text.len() == 16)
        .ok_or(format!("{text:?} is no instant"))
}

fn instants(texts: &[&str]) -> Result<Vec<NaiveDateTime>, String> {
    let read = texts.iter().map(|text| instant(text));
    let read = read.collect::<Result<Vec<_>, _>>()?;
    let rising = read.windows(2).all(|pair| pair[0] < pair[1]);
    ensure(rising, "instants out of order")?;
    Ok(read)
}

fn known(fault: Fault) -> Result<(), String> {
    match fault {
        Fault::Invalid(reason) | Fault::Unsupported(reason) => {
            let row = format!("| `{reason}` |");
            ensure(HOST.contains(&row), &format!("no reason {reason:?}"))
        }
        _ => Ok(()),
    }
}

/// A TZID is the zone of its member, and a name is of the table or of IANA.
fn fragment(text: &str, zone: &str) -> Result<(), String> {
    ensure(text.starts_with("DTSTART"), "a fragment has DTSTART first")?;
    let zoned = text
        .split(";TZID=")
        .skip(1)
        .map(|rest| rest.split(':').next());
    for id in zoned {
        ensure(id == Some(zone), &format!("the zone {id:?}"))?;
    }
    named(zone)
}

fn named(zone: &str) -> Result<(), String> {
    let made_up = MADE_UP.iter().any(|made| made.0 == zone);
    ensure(
        made_up || ["UTC", "America/New_York"].contains(&zone),
        &format!("the zone {zone:?}"),
    )
}

fn input(of: Input) -> Result<(), String> {
    match of {
        Input::Text(text, zone, _) => fragment(text, zone),
        Input::Set(members) => {
            ensure(!members.is_empty(), "an empty set")?;
            members.iter().try_for_each(|member| input(member.input))
        }
        Input::Series(text, zone, _, overrides) => {
            fragment(text, zone)?;
            let keyed = overrides
                .iter()
                .all(|text| text.starts_with("RECURRENCE-ID"));
            ensure(keyed, "an override has its key first")
        }
        Input::Spec(zone, _, calendars, excluded) => {
            let mut all = calendars.iter().chain(excluded);
            ensure(all.all(|at| at.0 < 24 && at.1 < 60), "an hour and a minute")?;
            named(zone)
        }
        Input::Own(own) => {
            let starts = instants(own.starts)?;
            for &(at, fault) in own.faults {
                ensure(!starts.contains(&instant(at)?), "a start and a fault")?;
                known(fault)?;
            }
            Ok(())
        }
    }
}

fn page(ask: Ask, found: &[&str], more: Option<&str>) -> Result<(), String> {
    let (Ask::Between(from, to, size, cursor) | Ask::Overlapping(from, to, size, cursor)) = ask
    else {
        return Err("the answer does not fit the question".into());
    };
    let starts = instants(found)?;
    let to = instant(to)?;
    ensure(instant(from)? < to && size > 0, "window or page size")?;
    ensure(starts.len() <= size, "too many items")?;
    ensure(starts.iter().all(|at| *at < to), "a start after the window")?;
    if let Some(cursor) = cursor.map(instant).transpose()? {
        let after = starts.iter().all(|at| *at > cursor);
        ensure(after, "a start before the cursor")?;
    }
    let full = more.is_none() || found.len() == size && found.last().copied() == more;
    ensure(full, "`more` is not the last item of a full page")
}

fn answer(ask: Ask, expect: Expect) -> Result<(), String> {
    match (ask, expect) {
        (Ask::Matches(at), Expect::Is(_)) => instant(at).map(|_| ()),
        (Ask::Next(after), Expect::Found(at)) => {
            ensure(instant(at)? > instant(after)?, "`next` is strict")
        }
        (Ask::Between(from, ..), Expect::Starts(found, more)) => {
            let from = instant(from)?;
            let inside = instants(found)?.iter().all(|at| *at >= from);
            ensure(inside, "a start before the window")?;
            page(ask, found, more)
        }
        (Ask::Overlapping(from, ..), Expect::Items(found, more)) => {
            let from = instant(from)?;
            for &(start, end) in found {
                let (start, end) = (instant(start)?, instant(end)?);
                ensure(end >= start, "an end before its start")?;
                ensure(end > from || start >= from, "an item before the window")?;
            }
            let starts: Vec<_> = found.iter().map(|item| item.0).collect();
            page(ask, &starts, more)
        }
        (Ask::Matches(at) | Ask::Next(at), Expect::Fails(fault)) => {
            instant(at)?;
            known(fault)
        }
        (Ask::Between(..) | Ask::Overlapping(..), Expect::Fails(fault)) => {
            page(ask, &[], None)?;
            known(fault)
        }
        _ => Err("the answer does not fit the question".into()),
    }
}

fn check(case: &Case) -> Result<(), String> {
    let kebab = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let named = !case.name.is_empty() && case.name.chars().all(kebab);
    ensure(named, "the name")?;
    ensure(RULES.contains(&case.rule), "no rule")?;
    ensure(case.why.ends_with('.'), "no derivation")?;
    ensure(orders(case.members).len() > 1, "only one order")?;
    case.members
        .iter()
        .try_for_each(|member| input(member.input))?;
    answer(case.ask, case.expect)
}

#[test]
fn cases_are_well_formed() {
    let mut names = BTreeSet::new();
    let mut faults = Vec::new();
    for case in cases() {
        if let Err(fault) = check(case) {
            faults.push(format!("{}: {fault}", case.name));
        }
        if !names.insert(case.name) {
            faults.push(format!("{}: the name is taken", case.name));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn each_sentence_is_in_its_document_and_has_a_case() {
    let (engine, temporal) = (flat(ENGINE), flat(TEMPORAL_PLANS));
    for rule in RULES {
        let text = if [SPEC, SPEC_LABEL, SPEC_EXCLUSION].contains(&rule) {
            &temporal
        } else {
            &engine
        };
        assert_eq!(text.matches(rule).count(), 1, "{rule}");
        assert!(cases().any(|case| case.rule == rule), "no case for {rule}");
    }
}

/// A test that evaluated nothing would accept a short list of orders.
#[test]
fn orders_are_all_there() {
    let member = |included, input| Member { included, input };
    let calendars = Input::Spec("UTC", Policy::Default, &[(1, 0), (2, 0)], &[(3, 0)]);
    let own = |needs| {
        Input::Own(Own {
            starts: &[],
            faults: &[],
            needs,
        })
    };
    const PAIR: &[Member] = &[
        Member {
            included: true,
            input: Input::Text("a", "UTC", Policy::Default),
        },
        Member {
            included: false,
            input: Input::Text("b", "UTC", Policy::Default),
        },
    ];
    let count = |members: &[Member]| {
        let all = orders(members);
        let distinct: BTreeSet<_> = all.iter().map(|order| format!("{order:?}")).collect();
        assert_eq!(distinct.len(), all.len());
        assert!(all.iter().all(|order| order.len() == members.len()));
        all.len()
    };
    assert_eq!(count(&[]), 1);
    assert_eq!(count(PAIR), 2);
    let three = [1, 2, 3].map(|needs| member(true, own(needs)));
    assert_eq!(count(&three), 6);
    // Two orders outside, and two inside for each.
    let nested = [member(true, Input::Set(PAIR)), member(false, own(1))];
    assert_eq!(count(&nested), 4);
    assert_eq!(count(&[member(true, calendars)]), 2);
}

/// Each entry waits for its package. A file that uses the table is no longer waited
/// for.
#[test]
fn waiting_files_do_not_run_the_cases() {
    for (file, text, package) in WAITING {
        assert!(
            !text.contains("set_cases"),
            "{file} waits for nothing ({package})"
        );
    }
}

/// Each fault that `check` looks for is found in a case that has it.
#[test]
fn the_check_finds_faults() {
    let named = |name: &str| *cases().find(|case| case.name == name).expect("it exists");
    let good = named("lookahead-is-excluded");
    let overlap = named("latest-end");
    const AT: &str = "20240308T120000Z";
    const LATER: &str = "20240308T130000Z";
    const AFTER: &str = "20240312T000000Z";
    const TWICE: Member = Member {
        included: true,
        input: Input::Own(Own {
            starts: &[AT],
            faults: &[(AT, Fault::MissingTime)],
            needs: 0,
        }),
    };
    const ELSEWHERE: Member = Member {
        included: true,
        input: Input::Text(
            "DTSTART;TZID=Mars/Base:20240308T120000",
            "UTC",
            Policy::Both,
        ),
    };
    let ask = |size, cursor| Ask::Between("20240308T100000Z", "20240311T000000Z", size, cursor);
    let bad = [
        (
            "the name",
            Case {
                name: "A b",
                ..good
            },
        ),
        ("no rule", Case { rule: "x", ..good }),
        ("no derivation", Case { why: "x", ..good }),
        (
            "only one order",
            Case {
                members: &[ELSEWHERE],
                ..good
            },
        ),
        (
            "a start and a fault",
            Case {
                members: &[TWICE, TWICE],
                ..good
            },
        ),
        (
            "the zone",
            Case {
                members: &[ELSEWHERE, ELSEWHERE],
                ..good
            },
        ),
        (
            "the answer does not fit",
            Case {
                expect: Expect::Is(true),
                ..good
            },
        ),
        (
            "a start before the cursor",
            Case {
                ask: ask(1, Some(LATER)),
                ..good
            },
        ),
        (
            "`more` is not",
            Case {
                expect: Expect::Starts(&[AT], Some(LATER)),
                ..good
            },
        ),
        (
            "too many items",
            Case {
                expect: Expect::Starts(&[AT, LATER], None),
                ..good
            },
        ),
        (
            "instants out of order",
            Case {
                ask: ask(9, None),
                expect: Expect::Starts(&[LATER, AT], None),
                ..good
            },
        ),
        (
            "a start after the window",
            Case {
                expect: Expect::Starts(&[AFTER], None),
                ..good
            },
        ),
        (
            "an item before the window",
            Case {
                expect: Expect::Items(&[(AT, LATER)], None),
                ..overlap
            },
        ),
        (
            "no reason",
            Case {
                expect: Expect::Fails(Fault::Invalid("Nonsense")),
                ..good
            },
        ),
        (
            "`next` is strict",
            Case {
                ask: Ask::Next(AT),
                expect: Expect::Found(AT),
                ..good
            },
        ),
    ];
    for (reason, case) in &bad {
        let fault = check(case).expect_err(reason);
        assert!(fault.starts_with(reason), "{fault:?} is not {reason:?}");
    }
}
