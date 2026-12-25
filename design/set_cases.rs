//! Hand-derived cases for a set in which a member fails.
//!
//! Each expected value was derived from "When a member of a set fails" in
//! `docs/engine.md`, for a Temporal plan from "Queries and work" in
//! `docs/temporal.md`, and from the zone changes below, before any program
//! evaluated it. `rule` quotes the sentence that decides the case and `why` holds
//! the rest of the derivation. Never paste what a program printed.
//!
//! The answer of a case holds for every order of its members, also of those inside
//! a set or a Temporal plan. A runner asks each of [`orders`] and compares all of
//! them with `expect`.
//!
//! The table names no implementation and uses none of their types, so the models
//! and the evaluator can run it. `set_table.rs` checks its form only.
//!
//! Every instant is `YYYYMMDDTHHMMSSZ`. A window goes up to but not including its
//! end. The span of a rejected label goes from its first to its last projection,
//! both included.
//!
//! Offsets used, with the instant of each change:
//!
//! | Zone | Change |
//! |---|---|
//! | America/New_York | −04:00 to −05:00 at 2023-11-05 06:00Z, back at 2024-03-10 07:00Z. −05:00 to −04:00 at 2025-03-09 07:00Z |
//! | Test/Fold | −04:00 to −05:00 at 2024-03-10 07:00Z |
//! | Test/LastGap | −05:00 to −04:00 at 9999-12-31 23:00Z |
//! | Test/LastFold | −04:00 to −05:00 at 9999-12-31 23:30Z |
//!
//! So in New York the readings from 02:00 to 03:00 are missing on March 10, 2024,
//! and in Test/Fold the same readings are repeated on that day.

type MadeUp = (&'static str, i64, &'static [(&'static str, i64)]);
/// Name, first offset, and each change with the offset from it on.
pub const MADE_UP: [MadeUp; 3] = [
    ("Test/Fold", -14_400, &[("20240310T070000Z", -18_000)]),
    ("Test/LastGap", -18_000, &[("99991231T230000Z", -14_400)]),
    ("Test/LastFold", -14_400, &[("99991231T233000Z", -18_000)]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// PRE_TRANSITION: a missing reading moves forward, a repeated one is the
    /// earlier.
    Default,
    /// A missing reading moves forward, a repeated one gives both instants.
    Both,
    /// Both kinds are an error.
    Strict,
}

/// An error that a member can return. The text is the name of the reason in
/// `docs/host.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    BudgetExceeded,
    MissingTime,
    RepeatedTime,
    OutOfRange,
    Invalid(&'static str),
    Unsupported(&'static str),
    MissingZone,
    InputLimit,
    Unsynchronized,
}

/// A caller's own type. Its occurrences have length zero.
///
/// Asked about some instants, it goes through them in ascending order. At a start
/// it stops with that start, and at a fault it fails. `matches` asks about one
/// instant. No instant is both.
#[derive(Clone, Copy, Debug)]
pub struct Own {
    pub starts: &'static [&'static str],
    pub faults: &'static [(&'static str, Fault)],
    /// With a smaller budget every query fails with `BudgetExceeded` at once.
    pub needs: usize,
}

/// An hour and a minute of every day, at second 0.
pub type Daily = (u32, u32);

#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// A fragment. The zone is that of its TZID, or UTC.
    Text(&'static str, &'static str, Policy),
    Set(&'static [Member]),
    /// A series: the fragment of its master, the zone, the policy, and the lines of
    /// each override.
    Series(&'static str, &'static str, Policy, &'static [&'static str]),
    /// A Temporal plan: its zone and policy, its structured calendars and its
    /// exclusion calendars.
    Spec(&'static str, Policy, &'static [Daily], &'static [Daily]),
    Own(Own),
}
use Input::*;

#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub included: bool,
    pub input: Input,
}

#[derive(Clone, Copy, Debug)]
pub enum Ask {
    Matches(&'static str),
    /// The first start after an instant.
    Next(&'static str),
    /// `between`, or `resume` with a cursor: from, to, page size, cursor.
    Between(&'static str, &'static str, usize, Option<&'static str>),
    /// `overlapping`, or `resume_overlapping` with a cursor whose start and key are
    /// this instant.
    Overlapping(&'static str, &'static str, usize, Option<&'static str>),
}
use Ask::*;

#[derive(Clone, Copy, Debug)]
pub enum Expect {
    Is(bool),
    Found(&'static str),
    /// A page of starts and its `more`.
    Starts(&'static [&'static str], Option<&'static str>),
    /// A page of starts with their ends and the start of its `more`.
    Items(
        &'static [(&'static str, &'static str)],
        Option<&'static str>,
    ),
    Fails(Fault),
}
use Expect::*;
use Fault::*;

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub name: &'static str,
    /// One of [`RULES`].
    pub rule: &'static str,
    pub members: &'static [Member],
    /// The budget of the query, [`AMPLE`] unless the case is about it.
    pub work: usize,
    pub ask: Ask,
    pub expect: Expect,
    /// The derivation.
    pub why: &'static str,
}

/// A budget that no case can use up, except by an [`Own`] that needs more.
pub const AMPLE: usize = 10_000_000;

/// Every order of the members, also of those inside a set and of the calendars of a
/// Temporal plan. The lists live as long as the program.
pub fn orders(members: &[Member]) -> Vec<Vec<Member>> {
    let mut out = vec![];
    for at in permutations(members.len()) {
        let mut found: Vec<Vec<Member>> = vec![vec![]];
        for member in at.into_iter().map(|i| members[i]) {
            let inputs = inputs(member.input);
            found = found
                .iter()
                .flat_map(|before| {
                    inputs.iter().map(move |&input| {
                        let next = Member { input, ..member };
                        before.iter().copied().chain([next]).collect()
                    })
                })
                .collect();
        }
        out.extend(found);
    }
    out
}

fn inputs(input: Input) -> Vec<Input> {
    match input {
        Set(members) => orders(members)
            .into_iter()
            .map(|order| Set(order.leak()))
            .collect(),
        Spec(zone, policy, calendars, excluded) => {
            let each = |list: &[Daily]| -> Vec<&'static [Daily]> {
                let of = |at: Vec<usize>| at.iter().map(|&i| list[i]).collect::<Vec<_>>();
                let lists = permutations(list.len()).into_iter();
                lists.map(|at| &*of(at).leak()).collect()
            };
            let (calendars, excluded) = (each(calendars), each(excluded));
            let pairs = calendars
                .iter()
                .flat_map(|c| excluded.iter().map(move |e| (*c, *e)));
            pairs.map(|(c, e)| Spec(zone, policy, c, e)).collect()
        }
        Text(..) | Series(..) | Own(_) => vec![input],
    }
}

/// Every order of the numbers below `n`.
fn permutations(n: usize) -> Vec<Vec<usize>> {
    let mut out = vec![vec![]];
    for i in 0..n {
        out = out
            .iter()
            .flat_map(|order| {
                (0..=order.len()).map(move |at| {
                    let mut longer = order.clone();
                    longer.insert(at, i);
                    longer
                })
            })
            .collect();
    }
    out
}

// ---------------------------------------------------------------- the sentences

pub const INCLUDED: &str =
    "If an included member fails, the set fails, even if another included member has a start there.";
pub const EXCLUDED: &str = "If an excluded member has the start, the start is excluded, even if another excluded member fails there.";
pub const NONE_HAS_IT: &str = "If none has it and one fails, the set fails.";
pub const NO_ANSWER: &str = "A member that fails at t does not count as having a start at t, even if one of its labels resolves to t.";
pub const ORDER: &str = "If several members fail in one step, the fault reported is the first of `BudgetExceeded`, `MissingTime`, `RepeatedTime`, `OutOfRange`.";
pub const OTHERS: &str = "Any other fault comes after these, by [its status code](host.md#status-codes), and two with one status by [the reason code](host.md#reason-codes).";
pub const INSTANTS: &str = "The instants of the faults do not matter.";
pub const EARLIEST: &str = "The query ends there, whatever a later step would report.";
pub const NOT_ASKED: &str =
    "If none of them has a start at t the answer is false, and no excluded member is asked.";
pub const AGAIN: &str = "If that start is excluded, both again from the instant after it";
pub const LOOKAHEAD: &str = "Each start that is found is tested, the lookahead too.";
pub const LATEST_END: &str =
    "An item has the latest end of the included members that have its start.";
pub const UNREPORTABLE: &str = "If that end cannot be reported, the page fails with `OutOfRange` after the test of its start and before the next search";
pub const WINDOW_ENDS: &str =
    "A search that would begin at the end of the window asks nobody and fails on nothing.";
pub const SAME_MEMBER: &str = "So a rejected label whose first projection is a start of the same member fails a set only if the set searches on after that start.";
pub const SEARCHED_FROM: &str = "In each one every included member is searched as a plan, from its own lower bound, from just after the cursor or from just after the last start that the set found, whichever is latest.";
pub const SEARCHED_TO: &str = "That search goes up to the member's first occurrence there that meets the window, excluded or not, or up to b if it has no such occurrence.";
pub const INNER: &str =
    "It follows these rules for its own members and reports one fault, which the outer set ranks.";
pub const NOT_FLAT: &str =
    "where one of two members fails and the other has the start, the set that includes both fails.";
pub const SERIES: &str = "rule 3 holds for the items of its overrides as well.";
pub const CHARGE: &str =
    "A step that asks n members is charged n units before the first of them is asked.";
pub const TOO_FEW: &str = "If fewer are left, it fails with `BudgetExceeded`.";
pub const SAME_BUDGET: &str =
    "Each of the n members then has all that is left after the charge, whatever the others spend.";
pub const FULL_CHARGE: &str =
    "The charge is the same if an excluded member settles the step before the others are asked.";
pub const INNER_END: &str = "If the end of an occurrence cannot be reported, a set that is a member still finds its start. Only the set that reports the item fails with `OutOfRange`.";
pub const SPEC: &str = "An error wins among the first and an answer among the second.";
pub const SPEC_LABEL: &str =
    "an included calendar fails only for a label that counts by the starts of the whole spec";
pub const SPEC_EXCLUSION: &str = "An exclusion calendar is asked alone, so it fails at a start of the spec that is the first projection of its rejected label.";

/// The sentences of `docs/engine.md` and, for the last three, of `docs/temporal.md`. Line
/// breaks do not count.
pub const RULES: [&str; 28] = [
    INCLUDED,
    EXCLUDED,
    NONE_HAS_IT,
    NO_ANSWER,
    ORDER,
    OTHERS,
    INSTANTS,
    EARLIEST,
    NOT_ASKED,
    AGAIN,
    LOOKAHEAD,
    LATEST_END,
    UNREPORTABLE,
    WINDOW_ENDS,
    SAME_MEMBER,
    SEARCHED_FROM,
    SEARCHED_TO,
    INNER,
    NOT_FLAT,
    SERIES,
    CHARGE,
    TOO_FEW,
    SAME_BUDGET,
    FULL_CHARGE,
    INNER_END,
    SPEC,
    SPEC_LABEL,
    SPEC_EXCLUSION,
];

// ---------------------------------------------------------------- members

const NY: &str = "America/New_York";

const fn with(input: Input) -> Member {
    Member {
        included: true,
        input,
    }
}
const fn less(input: Input) -> Member {
    Member {
        included: false,
        input,
    }
}
const fn utc(text: &'static str) -> Input {
    Text(text, "UTC", Policy::Default)
}
const fn own(
    starts: &'static [&'static str],
    faults: &'static [(&'static str, Fault)],
    needs: usize,
) -> Input {
    Own(Own {
        starts,
        faults,
        needs,
    })
}

/// 02:30 daily from March 8, 2024: 07:30Z on March 8 and 9, 06:30Z from March 11
/// on. On March 10 it is missing, with the span 06:30Z to 07:30Z.
const GAP: Input = Text(
    "DTSTART;TZID=America/New_York:20240308T023000\nRRULE:FREQ=DAILY",
    NY,
    Policy::Strict,
);
/// 02:30 daily from March 8, 2024: 06:30Z on March 8 and 9, 07:30Z from March 11
/// on. On March 10 it is repeated, with the span 06:30Z to 07:30Z.
const FOLD: Input = Text(
    "DTSTART;TZID=Test/Fold:20240308T023000\nRRULE:FREQ=DAILY",
    "Test/Fold",
    Policy::Strict,
);
/// March 10, 07:00Z, inside the span of GAP and of FOLD.
const SEVEN: Input = utc("DTSTART:20240310T070000Z");
const EIGHT: Input = utc("DTSTART:20240310T080000Z");
/// SEVEN and March 12, 00:00Z.
const SEVEN_AND_12: Input = utc("DTSTART:20240310T070000Z\nRDATE:20240312T000000Z");

/// A quarter past every hour from March 10 00:15 EST: 05:15Z, 06:15Z, 07:15Z and so
/// on. Between the last two the label 02:15 is missing, with the span 06:15Z to
/// 07:15Z. So 06:15Z is a start and the first projection, and 07:15Z a start and the
/// last one.
const HOURLY: Input = Text(
    "DTSTART;TZID=America/New_York:20240310T001500\nRRULE:FREQ=HOURLY",
    NY,
    Policy::Strict,
);
/// HOURLY for three hours each.
const HOURLY_FOR_3: Input = Text(
    "DTSTART;TZID=America/New_York:20240310T001500\nDURATION:PT3H\nRRULE:FREQ=HOURLY",
    NY,
    Policy::Strict,
);
/// 02:15 daily from March 8. It is missing on March 10, with the span 06:15Z to
/// 07:15Z, and nothing of it starts there.
const QUARTER_PAST_TWO: Input = Text(
    "DTSTART;TZID=America/New_York:20240308T021500\nRRULE:FREQ=DAILY",
    NY,
    Policy::Strict,
);
const SIX_TEN: Input = utc("DTSTART:20240310T061000Z");
const SIX_FIFTEEN: Input = utc("DTSTART:20240310T061500Z");
const SEVEN_FIFTEEN: Input = utc("DTSTART:20240310T071500Z");

/// 02:30 daily from March 8, 2025, 07:30Z. It is missing on March 9, 2025, with the
/// span 06:30Z to 07:30Z.
const GAP_2025: Input = Text(
    "DTSTART;TZID=America/New_York:20250308T023000\nRRULE:FREQ=DAILY",
    NY,
    Policy::Strict,
);
/// March 10 at 02:30 every year from 2023, 07:30Z. It is missing in 2024.
const YEARLY_GAP: Input = Text(
    "DTSTART;TZID=America/New_York:20230310T023000\nRRULE:FREQ=YEARLY",
    NY,
    Policy::Strict,
);
/// 01:30 daily from November 4, 2023. It is repeated on November 5, with the span
/// 05:30Z to 06:30Z.
const NOVEMBER_FOLD: Input = Text(
    "DTSTART;TZID=America/New_York:20231104T013000\nRRULE:FREQ=DAILY",
    NY,
    Policy::Strict,
);

/// 18:30 daily from December 29, 9999: 23:30Z on December 29 and 30. On December 31
/// it is missing, with the span 22:30Z to 23:30Z.
const LAST_GAP: Input = Text(
    "DTSTART;TZID=Test/LastGap:99991229T183000\nRRULE:FREQ=DAILY",
    "Test/LastGap",
    Policy::Strict,
);
/// 18:45 daily from December 29, 9999: 22:45Z on December 29 and 30. On December 31
/// it is repeated, with the span 22:45Z to 23:45Z.
const LAST_FOLD: Input = Text(
    "DTSTART;TZID=Test/LastFold:99991229T184500\nRRULE:FREQ=DAILY",
    "Test/LastFold",
    Policy::Strict,
);
/// 19:15 daily from December 29, 9999: 23:15Z on December 29 and 30. On December 31
/// it is repeated, at 23:15Z and at 00:15Z of the year 10000. The policy selects
/// both, so a query for the earlier one is `OutOfRange`, as in "Civil range errors at
/// a transition".
const LAST_BOTH: Input = Text(
    "DTSTART;TZID=Test/LastFold:99991229T191500\nRRULE:FREQ=DAILY",
    "Test/LastFold",
    Policy::Both,
);
/// Inside all three spans.
const LAST: Input = utc("DTSTART:99991231T231500Z");

/// GAP as a series, with the instance of March 9 moved to March 10 03:00 EDT, 07:00Z.
const MOVED_TO_SEVEN: Input = Series(
    "DTSTART;TZID=America/New_York:20240308T023000\nRRULE:FREQ=DAILY",
    NY,
    Policy::Strict,
    &["RECURRENCE-ID;TZID=America/New_York:20240309T023000\nDTSTART;TZID=America/New_York:20240310T030000"],
);
/// One start, moved to March 10 07:00Z. It never fails.
const ALONE_AT_SEVEN: Input = Series(
    "DTSTART:20240309T070000Z",
    "UTC",
    Policy::Default,
    &["RECURRENCE-ID:20240309T070000Z\nDTSTART:20240310T070000Z"],
);
/// A quarter past every hour from March 9 20:15 EST, 01:15Z, with the missing 02:15 of
/// HOURLY. The instance of 02:15Z is cancelled.
const HOURLY_SERIES: Input = Series(
    "DTSTART;TZID=America/New_York:20240309T201500\nRRULE:FREQ=HOURLY",
    NY,
    Policy::Strict,
    &["RECURRENCE-ID:20240310T021500Z\nSTATUS:CANCELLED"],
);

/// A type of the caller whose work is never enough.
const ENDLESS: Input = own(&[], &[], usize::MAX);
/// One start at 07:00Z, for any budget.
const OWN_SEVEN: Input = own(&["20240310T070000Z"], &[], 0);
/// No start, for any budget.
const OWN_NOTHING: Input = own(&[], &[], 0);
const fn failing(faults: &'static [(&'static str, Fault)]) -> Input {
    own(&[], faults, 0)
}

macro_rules! cases {
    ($($name:literal, $rule:expr, [$($member:expr),+], $ask:expr $(, work $work:expr)? => $expect:expr, $why:literal;)+) => {
        &[$(Case {
            name: $name,
            rule: $rule,
            members: &[$($member),+],
            work: [$($work,)? AMPLE][0],
            ask: $ask,
            expect: $expect,
            why: $why,
        }),+]
    };
}

/// `matches`, for included and excluded members.
pub const MATCHES: &[Case] = cases![
    "included-gap-beside-a-start", INCLUDED,
        [with(GAP), with(SEVEN)], Matches("20240310T070000Z")
        => Fails(MissingTime), "07:00Z is in the span of the missing 02:30.";
    "included-fold-beside-a-start", INCLUDED,
        [with(FOLD), with(SEVEN)], Matches("20240310T070000Z")
        => Fails(RepeatedTime), "07:00Z is in the span of the repeated 02:30.";
    "included-out-of-range-beside-a-start", INCLUDED,
        [with(LAST_BOTH), with(LAST)], Matches("99991231T231500Z")
        => Fails(OutOfRange), "The policy selects 23:15Z and 00:15Z of the year 10000.";
    "included-budget-beside-a-start", INCLUDED,
        [with(ENDLESS), with(SEVEN)], Matches("20240310T070000Z")
        => Fails(BudgetExceeded), "One member has the start and the other cannot answer within the budget.";
    "included-gap-beside-no-start", INCLUDED,
        [with(GAP), with(EIGHT)], Matches("20240310T070000Z")
        => Fails(MissingTime), "Nothing starts at 07:00Z, and one member fails there.";
    "included-gap-is-over", INCLUDED,
        [with(GAP), with(EIGHT)], Matches("20240310T080000Z")
        => Is(true), "The span ended at 07:30Z, so no member fails.";
    "included-start-at-its-own-first-projection", INCLUDED,
        [with(HOURLY), with(SIX_FIFTEEN)], Matches("20240310T061500Z")
        => Is(true), "06:15Z is a start of the hourly plan and thus its cutoff. A label whose first projection is the cutoff does not fail it.";
    "included-first-projection-at-the-start-of-another", INCLUDED,
        [with(QUARTER_PAST_TWO), with(SIX_FIFTEEN)], Matches("20240310T061500Z")
        => Fails(MissingTime), "06:15Z is no start of the plan with the missing label, so that plan fails there. That another member has the start does not move its cutoff.";
    "excluded-start-beside-a-failure", EXCLUDED,
        [with(SEVEN), less(GAP), less(SEVEN)], Matches("20240310T070000Z")
        => Is(false), "One excluded member has the start, and the other is not needed.";
    "excluded-start-beside-out-of-range", EXCLUDED,
        [with(LAST), less(LAST_BOTH), less(LAST)], Matches("99991231T231500Z")
        => Is(false), "The same with a member that is out of range.";
    "excluded-start-beside-the-budget", EXCLUDED,
        [with(SEVEN), less(ENDLESS), less(SEVEN)], Matches("20240310T070000Z")
        => Is(false), "An answer wins over `BudgetExceeded` too. A larger budget would not change it.";
    "excluded-failure-alone", NONE_HAS_IT,
        [with(SEVEN), less(GAP)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The one excluded member fails.";
    "excluded-failure-beside-no-start", NONE_HAS_IT,
        [with(SEVEN), less(GAP), less(EIGHT)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The other excluded member answers false, which settles nothing.";
    "excluded-is-not-asked", NOT_ASKED,
        [with(EIGHT), less(GAP)], Matches("20240310T070000Z")
        => Is(false), "The included member has no start at 07:00Z, where the excluded one would fail.";
    "excluded-failure-with-its-own-label", NO_ANSWER,
        [with(SEVEN_FIFTEEN), less(HOURLY)], Matches("20240310T071500Z")
        => Fails(MissingTime), "03:15 EDT is 07:15Z, but the span of the missing 02:15 reaches it, so the hourly plan fails and excludes nothing.";
    "excluded-failure-with-its-own-label-and-a-start", EXCLUDED,
        [with(SEVEN_FIFTEEN), less(HOURLY), less(SEVEN_FIFTEEN)], Matches("20240310T071500Z")
        => Is(false), "The third member gives the answer that the hourly one does not.";
    "included-failure-with-its-own-label", NO_ANSWER,
        [with(HOURLY), with(EIGHT)], Matches("20240310T071500Z")
        => Fails(MissingTime), "The label 03:15 resolves to 07:15Z, and the plan fails there all the same.";
    "included-failure-and-excluded-start", EARLIEST,
        [with(GAP), with(SEVEN), less(SEVEN)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The test of the included members fails, so the excluded one is never asked.";
    "both-kinds-at-once", EARLIEST,
        [with(FOLD), with(SEVEN), less(GAP), less(SEVEN)], Matches("20240310T070000Z")
        => Fails(RepeatedTime), "In each kind one member fails and one has the start. The included ones are asked first, and an error wins there.";
    "included-fault-before-an-excluded-one", EARLIEST,
        [with(FOLD), with(SEVEN), less(GAP)], Matches("20240310T070000Z")
        => Fails(RepeatedTime), "`MissingTime` comes first within one step only. It is the fault of the second step.";
];

/// Several faults in one step.
pub const FAULTS: &[Case] = cases![
    "budget-before-missing", ORDER,
        [with(ENDLESS), with(GAP)], Matches("20240310T070000Z")
        => Fails(BudgetExceeded), "Both fail at 07:00Z.";
    "budget-before-repeated", ORDER,
        [with(ENDLESS), with(FOLD)], Matches("20240310T070000Z")
        => Fails(BudgetExceeded), "Both fail at 07:00Z.";
    "budget-before-out-of-range", ORDER,
        [with(ENDLESS), with(LAST_BOTH)], Matches("99991231T231500Z")
        => Fails(BudgetExceeded), "Both fail at 23:15Z.";
    "missing-before-repeated", ORDER,
        [with(GAP), with(FOLD)], Matches("20240310T070000Z")
        => Fails(MissingTime), "Both fail at 07:00Z.";
    "missing-before-out-of-range", ORDER,
        [with(LAST_GAP), with(LAST_BOTH)], Matches("99991231T231500Z")
        => Fails(MissingTime), "23:15Z is in the span 22:30Z to 23:30Z of the missing label.";
    "repeated-before-out-of-range", ORDER,
        [with(LAST_FOLD), with(LAST_BOTH)], Matches("99991231T231500Z")
        => Fails(RepeatedTime), "23:15Z is in the span 22:45Z to 23:45Z of the repeated label.";
    "three-faults", ORDER,
        [with(LAST_FOLD), with(LAST_BOTH), with(LAST_GAP)], Matches("99991231T231500Z")
        => Fails(MissingTime), "All three fail at 23:15Z.";
    "four-faults", ORDER,
        [with(LAST_FOLD), with(LAST_BOTH), with(LAST_GAP), with(ENDLESS)], Matches("99991231T231500Z")
        => Fails(BudgetExceeded), "All four fail at 23:15Z.";
    "excluded-missing-before-repeated", ORDER,
        [with(SEVEN), less(GAP), less(FOLD)], Matches("20240310T070000Z")
        => Fails(MissingTime), "Both excluded members fail and none has the start.";
    "excluded-budget-before-missing", ORDER,
        [with(SEVEN), less(GAP), less(ENDLESS)], Matches("20240310T070000Z")
        => Fails(BudgetExceeded), "With a larger budget the second might have the start, so the first fault is not final.";
    "excluded-repeated-before-out-of-range", ORDER,
        [with(LAST), less(LAST_BOTH), less(LAST_FOLD)], Matches("99991231T231500Z")
        => Fails(RepeatedTime), "Both excluded members fail and none has the start.";
    "search-missing-before-repeated", ORDER,
        [with(GAP), with(FOLD)], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The first search meets both labels.";
    "search-repeated-before-out-of-range", ORDER,
        [with(LAST_FOLD), with(LAST_BOTH)], Between("99991231T220000Z", "99991231T234500Z", 9, None)
        => Fails(RepeatedTime), "The first search meets both labels: 22:45Z and 23:15Z are before the end of the window.";
    "overlap-missing-before-repeated", ORDER,
        [with(GAP), with(FOLD)], Overlapping("20240310T064500Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "Both spans, 06:30Z to 07:30Z, reach the lower bound 06:45Z.";
    "a-later-label-ranks-first", INSTANTS,
        [with(NOVEMBER_FOLD), with(YEARLY_GAP)], Between("20231105T000000Z", "20240401T000000Z", 9, None)
        => Fails(MissingTime), "The first search fails in both members: at the repeated label of November 5, and at the missing one of March 10, since the yearly plan has no start in the window. The missing label is later and ranks first.";
    "out-of-range-before-unsupported", OTHERS,
        [with(LAST_BOTH), with(failing(&[("99991231T231500Z", Unsupported("CronBackwardChange"))]))], Matches("99991231T231500Z")
        => Fails(OutOfRange), "The other fault is that of a Vixie plan at a change of three hours backward. It is none of the first four.";
    "budget-before-a-callers-fault", ORDER,
        [with(ENDLESS), with(failing(&[("20240310T070000Z", Invalid("Cursor"))]))], Matches("20240310T070000Z")
        => Fails(BudgetExceeded), "`BudgetExceeded` is before every other fault.";
    "invalid-before-unsupported", OTHERS,
        [with(failing(&[("20240310T070000Z", Unsupported("Property"))])), with(failing(&[("20240310T070000Z", Invalid("RangeOrPageSize"))]))], Matches("20240310T070000Z")
        => Fails(Invalid("RangeOrPageSize")), "The status codes are 3 and 4.";
    "unsupported-before-missing-zone", OTHERS,
        [with(failing(&[("20240310T070000Z", MissingZone)])), with(failing(&[("20240310T070000Z", Unsupported("Property"))]))], Matches("20240310T070000Z")
        => Fails(Unsupported("Property")), "The status codes are 4 and 5.";
    "missing-zone-before-input-limit", OTHERS,
        [with(failing(&[("20240310T070000Z", InputLimit)])), with(failing(&[("20240310T070000Z", MissingZone)]))], Matches("20240310T070000Z")
        => Fails(MissingZone), "The status codes are 5 and 7.";
    "input-limit-before-unsynchronized", OTHERS,
        [with(failing(&[("20240310T070000Z", Unsynchronized)])), with(failing(&[("20240310T070000Z", InputLimit)]))], Matches("20240310T070000Z")
        => Fails(InputLimit), "The status codes are 7 and 9.";
    "two-reasons-of-one-status", OTHERS,
        [with(failing(&[("20240310T070000Z", Invalid("RangeOrPageSize"))])), with(failing(&[("20240310T070000Z", Invalid("Cursor"))]))], Matches("20240310T070000Z")
        => Fails(Invalid("Cursor")), "The reason codes are 100 and 106.";
    "excluded-start-beside-a-callers-fault", EXCLUDED,
        [with(SEVEN), less(failing(&[("20240310T070000Z", Invalid("Cursor"))])), less(SEVEN)], Matches("20240310T070000Z")
        => Is(false), "An answer wins over any fault.";
];

/// `next`, `between` and `resume`.
pub const STARTS: &[Case] = cases![
    "next-meets-a-later-label", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T060000Z"))], Next("20240309T073000Z")
        => Fails(MissingTime), "The other member has 06:00Z, before the span. But the search asks the daily plan for its next start, March 11, and it meets the missing label on the way.";
    "next-ends-before-the-label", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T060000Z"))], Next("20240308T080000Z")
        => Found("20240309T073000Z"), "The daily plan answers March 9 02:30 EST without reaching March 10.";
    "next-passes-an-excluded-start", AGAIN,
        [with(SEVEN_AND_12), less(GAP), less(SEVEN)], Next("20240310T000000Z")
        => Found("20240312T000000Z"), "07:00Z is excluded although the daily plan fails there. At March 12 00:00Z the daily plan has no start and does not fail.";
    "next-fails-at-an-excluded-failure", NONE_HAS_IT,
        [with(SEVEN_AND_12), less(GAP), less(EIGHT)], Next("20240310T000000Z")
        => Fails(MissingTime), "07:00Z is found first, and its test fails.";
    "between-gap-beside-a-start", INCLUDED,
        [with(GAP), with(SEVEN)], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The daily plan has no start in the window, so its search goes to the end and meets the label.";
    "between-gap-beside-a-start-with-a-page-of-one", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T010000Z\nRDATE:20240310T020000Z"))], Between("20240310T000000Z", "20240311T000000Z", 1, None)
        => Fails(MissingTime), "The other member has the item and the lookahead long before the label. The first search fails in the daily plan all the same.";
    "between-ends-at-the-first-projection", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T060000Z"))], Between("20240310T000000Z", "20240310T063000Z", 9, None)
        => Starts(&["20240310T060000Z"], None), "06:30Z is not before the end of the window.";
    "between-excluded-start-beside-a-failure", EXCLUDED,
        [with(SEVEN), less(GAP), less(SEVEN)], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Starts(&[], None), "The only start is excluded.";
    "between-excluded-failure", NONE_HAS_IT,
        [with(SEVEN), less(GAP), less(EIGHT)], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The test of 07:00Z fails.";
    "between-both-kinds-at-once", EARLIEST,
        [with(FOLD), with(SEVEN), less(GAP), less(SEVEN)], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(RepeatedTime), "The first search fails before any start is tested.";
    "lookahead-fails-its-test", LOOKAHEAD,
        [with(utc("DTSTART:20240308T120000Z\nRDATE:20240310T070000Z")), less(GAP), less(EIGHT)], Between("20240308T100000Z", "20240311T000000Z", 1, None)
        => Fails(MissingTime), "March 8 12:00Z is the item. The next start, 07:00Z, has to be tested to know `more`.";
    "lookahead-is-excluded", LOOKAHEAD,
        [with(utc("DTSTART:20240308T120000Z\nRDATE:20240310T070000Z")), less(GAP), less(SEVEN)], Between("20240308T100000Z", "20240311T000000Z", 1, None)
        => Starts(&["20240308T120000Z"], None), "07:00Z is excluded, and nothing follows it in the window.";
    "test-before-a-later-search", EARLIEST,
        [with(SEVEN), with(GAP_2025), less(FOLD)], Between("20240310T000000Z", "20250401T000000Z", 9, None)
        => Fails(RepeatedTime), "The first search finds 07:00Z, and March 8, 2025 in the other member. The test of 07:00Z fails. The missing March 9, 2025 would be met by a later search.";
    "search-before-a-later-search", EARLIEST,
        [with(FOLD), with(GAP_2025)], Between("20240309T000000Z", "20250401T000000Z", 9, None)
        => Fails(RepeatedTime), "The first search finds March 9 06:30Z. The second fails at the repeated March 10, while the other member still answers March 8, 2025.";
    "last-second-of-the-window", SAME_MEMBER,
        [with(HOURLY), with(SIX_TEN)], Between("20240310T060000Z", "20240310T061501Z", 9, None)
        => Starts(&["20240310T061000Z", "20240310T061500Z"], None), "Each search of the hourly plan ends at its start 06:15Z, the first projection of the missing 02:15. The next search would begin at the end of the window.";
    "one-second-more", SAME_MEMBER,
        [with(HOURLY), with(SIX_TEN)], Between("20240310T060000Z", "20240310T061502Z", 9, None)
        => Fails(MissingTime), "After 06:15Z the set searches from 06:15:01Z, inside the span.";
    "last-second-with-the-start-of-another", SAME_MEMBER,
        [with(QUARTER_PAST_TWO), with(SIX_FIFTEEN)], Between("20240310T060000Z", "20240310T061501Z", 9, None)
        => Fails(MissingTime), "06:15Z is no start of the plan with the missing label. The search of that plan goes up to the end of the window, after the first projection.";
    "last-second-with-an-excluded-failure", NONE_HAS_IT,
        [with(SIX_FIFTEEN), less(QUARTER_PAST_TWO), less(EIGHT)], Between("20240310T060000Z", "20240310T061501Z", 9, None)
        => Fails(MissingTime), "The test of 06:15Z fails, since the excluded plan has no start there.";
    "last-second-with-an-excluded-start", EXCLUDED,
        [with(SIX_FIFTEEN), less(QUARTER_PAST_TWO), less(HOURLY)], Between("20240310T060000Z", "20240310T061501Z", 9, None)
        => Starts(&[], None), "The hourly plan has the start and does not fail at it. The daily one fails there.";
    "resume-at-the-end-of-the-window", WINDOW_ENDS,
        [with(QUARTER_PAST_TWO), with(SIX_FIFTEEN)], Between("20240310T060000Z", "20240310T061501Z", 9, Some("20240310T061500Z"))
        => Starts(&[], None), "The search would begin at 06:15:01Z, the end of the window.";
    "resume-inside-the-span", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T120000Z"))], Between("20240308T000000Z", "20240312T000000Z", 9, Some("20240310T070000Z"))
        => Fails(MissingTime), "The search begins at 07:00:01Z, and the span ends at 07:30Z.";
    "resume-after-the-span", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T120000Z"))], Between("20240308T000000Z", "20240312T000000Z", 9, Some("20240310T080000Z"))
        => Starts(&["20240310T120000Z", "20240311T063000Z"], None), "The search begins at 08:00:01Z.";
];

/// `overlapping` and `resume_overlapping`.
pub const OVERLAPS: &[Case] = cases![
    "latest-end", LATEST_END,
        [with(utc("DTSTART:20240310T071500Z\nDURATION:PT1H")), with(utc("DTSTART:20240310T071500Z\nDURATION:PT3H"))], Overlapping("20240310T090000Z", "20240310T093000Z", 9, None)
        => Items(&[("20240310T071500Z", "20240310T101500Z")], None), "The short one ended at 08:15Z.";
    "the-failing-member-has-the-latest-end", INCLUDED,
        [with(HOURLY_FOR_3), with(utc("DTSTART:20240310T071500Z\nDURATION:PT1H"))], Overlapping("20240310T070000Z", "20240310T071600Z", 9, Some("20240310T061500Z"))
        => Fails(MissingTime), "Both have 07:15Z, and the hourly plan would end it at 10:15Z. But its search from 06:15:01Z meets the missing 02:15. An item that ends at 08:15Z would be wrong.";
    "overlap-last-second-of-the-window", SAME_MEMBER,
        [with(HOURLY_FOR_3), with(utc("DTSTART:20240310T061500Z\nDURATION:PT1H"))], Overlapping("20240310T061500Z", "20240310T061501Z", 9, None)
        => Items(&[("20240310T051500Z", "20240310T081500Z"), ("20240310T061500Z", "20240310T091500Z")], None), "The hourly plan is searched from 06:15:00Z − 3 h + 1 s = 03:15:01Z. Its search after 05:15Z ends at its start 06:15Z, and nothing is searched after that.";
    "overlap-one-second-more", SAME_MEMBER,
        [with(HOURLY_FOR_3), with(utc("DTSTART:20240310T061500Z\nDURATION:PT1H"))], Overlapping("20240310T061500Z", "20240310T061502Z", 9, None)
        => Fails(MissingTime), "The set searches on from 06:15:01Z, inside the span.";
    "overlap-last-second-with-the-start-of-another", SEARCHED_TO,
        [with(QUARTER_PAST_TWO), with(SIX_FIFTEEN)], Overlapping("20240310T060000Z", "20240310T061501Z", 9, None)
        => Fails(MissingTime), "The plan with the missing label has no occurrence that meets the window, so it is searched up to b, 06:15:01Z, after the first projection.";
    "overlap-resumed-at-the-end-of-the-window", WINDOW_ENDS,
        [with(QUARTER_PAST_TWO), with(SIX_FIFTEEN)], Overlapping("20240310T060000Z", "20240310T061501Z", 9, Some("20240310T061500Z"))
        => Items(&[], None), "The search would begin at b.";
    "a-label-before-the-bound-of-its-member", SEARCHED_FROM,
        [with(GAP), with(utc("DTSTART:20240310T060000Z\nDURATION:PT4H"))], Overlapping("20240310T080000Z", "20240310T090000Z", 9, None)
        => Items(&[("20240310T060000Z", "20240310T100000Z")], None), "The daily plan has no length and is searched from 08:00Z, after the span. Only the other member is searched from 04:00:01Z.";
    "overlap-gap-beside-a-start", INCLUDED,
        [with(GAP), with(utc("DTSTART:20240310T070000Z\nDURATION:PT1H"))], Overlapping("20240310T070000Z", "20240310T080000Z", 9, None)
        => Fails(MissingTime), "The daily plan is searched from 07:00Z, inside the span.";
    "overlap-excluded-start-beside-a-failure", EXCLUDED,
        [with(utc("DTSTART:20240310T071500Z\nDURATION:PT1H")), less(HOURLY_FOR_3), less(SEVEN_FIFTEEN)], Overlapping("20240310T070000Z", "20240310T073000Z", 9, None)
        => Items(&[], None), "The hourly plan fails at 07:15Z and the other excluded member has it.";
    "overlap-excluded-failure", NO_ANSWER,
        [with(utc("DTSTART:20240310T071500Z\nDURATION:PT1H")), less(HOURLY_FOR_3), less(EIGHT)], Overlapping("20240310T070000Z", "20240310T073000Z", 9, None)
        => Fails(MissingTime), "The hourly plan has a label at 07:15Z, but it fails there.";
    "overlap-lookahead-is-excluded", LOOKAHEAD,
        [with(utc("DTSTART:20240310T050000Z\nDURATION:PT1H\nRDATE:20240310T070000Z")), less(GAP), less(SEVEN)], Overlapping("20240310T040000Z", "20240310T080000Z", 1, None)
        => Items(&[("20240310T050000Z", "20240310T060000Z")], None), "07:00Z is excluded, and nothing follows it.";
    "test-before-an-unreportable-end", UNREPORTABLE,
        [with(utc("DTSTART:99991231T230000Z\nDURATION:PT2H")), less(LAST_GAP), less(LAST)], Overlapping("99991231T220000Z", "99991231T233000Z", 9, None)
        => Fails(MissingTime), "The end would be in the year 10000. The test of 23:00Z comes first and fails.";
    "excluded-start-with-an-unreportable-end", UNREPORTABLE,
        [with(utc("DTSTART:99991231T230000Z\nDURATION:PT2H")), less(LAST_GAP), less(utc("DTSTART:99991231T230000Z"))], Overlapping("99991231T220000Z", "99991231T233000Z", 9, None)
        => Items(&[], None), "An excluded start has no end to report.";
    "unreportable-end-before-the-next-search", UNREPORTABLE,
        [with(utc("DTSTART:99991230T233000Z\nDURATION:P1DT1H")), with(LAST_GAP)], Overlapping("99991230T230000Z", "99991231T233000Z", 9, None)
        => Fails(OutOfRange), "Both have December 30 23:30Z, and the later end is in the year 10000. The next search would meet the missing label of December 31, but there is none.";
];

/// Sets in a set.
pub const NESTED: &[Case] = cases![
    "included-set-fails", INNER,
        [with(Set(&[with(GAP), with(SEVEN)])), with(SEVEN)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The inner set fails, because an included member of it does. In the outer set that error wins.";
    "excluded-set-fails", NOT_FLAT,
        [with(SEVEN), less(Set(&[with(GAP), with(SEVEN)]))], Matches("20240310T070000Z")
        => Fails(MissingTime), "Within the inner set an error wins. If the two members were excluded one by one, 07:00Z would be excluded: `excluded-start-beside-a-failure`.";
    "excluded-set-fails-beside-a-start", EXCLUDED,
        [with(SEVEN), less(Set(&[with(GAP), with(SEVEN)])), less(SEVEN)], Matches("20240310T070000Z")
        => Is(false), "The set fails, and the other excluded member has the start.";
    "included-set-with-an-excluded-start", INNER,
        [with(Set(&[with(SEVEN), less(GAP), less(SEVEN)])), with(SEVEN)], Matches("20240310T070000Z")
        => Is(true), "The inner set answers false, since its start is excluded. The other member has it.";
    "excluded-set-that-does-not-ask", INNER,
        [with(SEVEN), less(Set(&[with(EIGHT), less(GAP)]))], Matches("20240310T070000Z")
        => Is(true), "The inner set has no included start at 07:00Z, so it answers false and does not fail.";
    "the-fault-of-the-inner-step", INNER,
        [with(Set(&[with(FOLD), less(GAP)])), with(SEVEN)], Matches("20240310T070000Z")
        => Fails(RepeatedTime), "The first step of the inner set fails with this. Its excluded member is not asked.";
    "the-outer-set-ranks", INNER,
        [with(Set(&[with(FOLD), with(SEVEN)])), with(GAP)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The inner set reports `RepeatedTime`, the other member `MissingTime`.";
    "between-with-an-inner-set", NOT_FLAT,
        [with(SEVEN), less(Set(&[with(GAP), with(SEVEN)]))], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The test of 07:00Z asks the inner set, which fails.";
    "next-with-an-inner-set", INNER,
        [with(Set(&[with(SEVEN_AND_12), less(GAP), less(SEVEN)])), with(utc("DTSTART:20240313T000000Z"))], Next("20240310T000000Z")
        => Found("20240312T000000Z"), "The inner set passes its excluded start and answers March 12.";
    "overlap-with-an-inner-set", INNER,
        [with(Set(&[with(GAP), with(SEVEN)])), with(utc("DTSTART:20240310T050000Z\nDURATION:PT1H"))], Overlapping("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The first search of the inner set fails.";
    "latest-end-of-an-inner-set", LATEST_END,
        [with(Set(&[with(utc("DTSTART:20240310T071500Z\nDURATION:PT1H")), with(utc("DTSTART:20240310T071500Z\nDURATION:PT3H"))])), with(utc("DTSTART:20240310T071500Z\nDURATION:PT2H"))], Overlapping("20240310T070000Z", "20240310T073000Z", 9, None)
        => Items(&[("20240310T071500Z", "20240310T101500Z")], None), "The inner set reports 10:15Z and the other member 09:15Z.";
    "unreportable-end-of-an-inner-set", INNER_END,
        [with(Set(&[with(utc("DTSTART:99991231T230000Z\nDURATION:PT2H")), with(utc("DTSTART:99991231T223000Z"))])), with(utc("DTSTART:99991231T230000Z\nDURATION:PT30M"))], Overlapping("99991231T220000Z", "99991231T234500Z", 9, None)
        => Fails(OutOfRange), "Both have 23:00Z. The inner set would end it in the year 10000 and the other member at 23:30Z, and the latest end counts.";
    "excluded-start-with-an-unreportable-end-of-an-inner-set", INNER_END,
        [with(Set(&[with(utc("DTSTART:99991231T230000Z\nDURATION:PT2H")), with(utc("DTSTART:99991231T223000Z"))])), less(utc("DTSTART:99991231T230000Z"))], Overlapping("99991231T220000Z", "99991231T234500Z", 9, None)
        => Items(&[("99991231T223000Z", "99991231T223000Z")], None), "The inner set answers 22:30Z and then 23:00Z. The outer set excludes the second, so nobody reports its end.";
    "lookahead-with-an-unreportable-end-of-an-inner-set", INNER_END,
        [with(Set(&[with(utc("DTSTART:99991231T230000Z\nDURATION:PT2H")), with(utc("DTSTART:99991231T223000Z"))])), less(utc("DTSTART:99991231T221500Z"))], Overlapping("99991231T220000Z", "99991231T234500Z", 1, None)
        => Items(&[("99991231T223000Z", "99991231T223000Z")], Some("99991231T223000Z")), "23:00Z is the lookahead, which needs no reportable end.";
    "last-second-in-an-inner-set", WINDOW_ENDS,
        [with(Set(&[with(HOURLY), with(SIX_TEN)])), with(utc("DTSTART:20240310T061200Z"))], Between("20240310T060000Z", "20240310T061501Z", 9, None)
        => Starts(&["20240310T061000Z", "20240310T061200Z", "20240310T061500Z"], None), "Each search of the hourly plan ends at 06:15Z, and neither set searches after it.";
];

/// A series as a member.
pub const OF_SERIES: &[Case] = cases![
    "included-series-fails", INCLUDED,
        [with(MOVED_TO_SEVEN), with(SEVEN)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The master is searched over 07:00Z, inside the span of its missing 02:30.";
    "excluded-series-fails-at-its-own-override", SERIES,
        [with(SEVEN), less(MOVED_TO_SEVEN)], Matches("20240310T070000Z")
        => Fails(MissingTime), "An override of the series starts at 07:00Z. The series fails there, so it excludes nothing.";
    "excluded-series-fails-beside-a-start", EXCLUDED,
        [with(SEVEN), less(MOVED_TO_SEVEN), less(SEVEN)], Matches("20240310T070000Z")
        => Is(false), "The other excluded member has the start.";
    "excluded-series-has-the-start", EXCLUDED,
        [with(SEVEN), less(ALONE_AT_SEVEN), less(GAP)], Matches("20240310T070000Z")
        => Is(false), "The series has an override at 07:00Z and does not fail. The daily plan fails.";
    "included-series-beside-a-failure", INCLUDED,
        [with(ALONE_AT_SEVEN), with(GAP)], Between("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The series has 07:00Z, and the first search fails in the daily plan.";
    "series-and-plan-fail", ORDER,
        [with(MOVED_TO_SEVEN), with(FOLD)], Matches("20240310T070000Z")
        => Fails(MissingTime), "The series fails with `MissingTime` and the plan with `RepeatedTime`.";
    "next-with-a-failing-series", INCLUDED,
        [with(MOVED_TO_SEVEN), with(utc("DTSTART:20240310T060000Z"))], Next("20240309T080000Z")
        => Fails(MissingTime), "The first instance of the master after the cursor is March 11, beyond the missing label.";
    "overlap-with-a-failing-series", INCLUDED,
        [with(MOVED_TO_SEVEN), with(utc("DTSTART:20240310T070000Z\nDURATION:PT1H"))], Overlapping("20240310T000000Z", "20240311T000000Z", 9, None)
        => Fails(MissingTime), "The master has no instance in the window and is searched to its end.";
    "last-second-with-a-series", SAME_MEMBER,
        [with(HOURLY_SERIES), with(SIX_TEN)], Between("20240310T060000Z", "20240310T061501Z", 9, None)
        => Starts(&["20240310T061000Z", "20240310T061500Z"], None), "As for the hourly plan: the search of the master ends at its start 06:15Z, and the set asks no more.";
    "one-second-more-with-a-series", SAME_MEMBER,
        [with(HOURLY_SERIES), with(SIX_TEN)], Between("20240310T060000Z", "20240310T061502Z", 9, None)
        => Fails(MissingTime), "The set asks again from 06:15:01Z, inside the span.";
];

/// What a query spends.
pub const BUDGET: &[Case] = cases![
    "two-members-have-the-same-budget", SAME_BUDGET,
        [with(own(&["20240310T070000Z"], &[], 8)), with(own(&[], &[], 8))], Matches("20240310T070000Z"), work 10
        => Is(true), "10 − 2 = 8 for each, and each needs 8.";
    "no-member-has-more", SAME_BUDGET,
        [with(own(&["20240310T070000Z"], &[], 9)), with(own(&[], &[], 1))], Matches("20240310T070000Z"), work 10
        => Fails(BudgetExceeded), "The first has 8 and needs 9. A charge for each member as it is asked would leave it 9 if it came first.";
    "the-budget-runs-out-in-one-member", INCLUDED,
        [with(own(&[], &[], 8)), with(OWN_SEVEN)], Matches("20240310T070000Z"), work 9
        => Fails(BudgetExceeded), "9 − 2 = 7 is not enough for the first. The other has the start.";
    "excluded-members-have-the-same-budget", SAME_BUDGET,
        [with(OWN_SEVEN), less(own(&[], &[], 8)), less(OWN_NOTHING)], Matches("20240310T070000Z"), work 11
        => Is(true), "11 − 1 = 10 after the first step, and 10 − 2 = 8 for each excluded member.";
    "the-budget-runs-out-in-an-excluded-member", NONE_HAS_IT,
        [with(OWN_SEVEN), less(own(&[], &[], 8)), less(OWN_NOTHING)], Matches("20240310T070000Z"), work 10
        => Fails(BudgetExceeded), "10 − 1 − 2 = 7 is not enough, and the other excluded member has no start.";
    "the-budget-runs-out-beside-an-excluded-start", EXCLUDED,
        [with(OWN_SEVEN), less(own(&[], &[], 8)), less(OWN_SEVEN)], Matches("20240310T070000Z"), work 10
        => Is(false), "7 is not enough for one, and the other has the start.";
    "fewer-units-than-members", TOO_FEW,
        [with(OWN_SEVEN), with(OWN_NOTHING), with(OWN_NOTHING)], Matches("20240310T070000Z"), work 2
        => Fails(BudgetExceeded), "The step costs 3.";
    "as-many-units-as-members", CHARGE,
        [with(OWN_SEVEN), with(OWN_NOTHING), with(OWN_NOTHING)], Matches("20240310T070000Z"), work 3
        => Is(true), "The step costs 3 and leaves 0, which is all that these members need.";
    "fewer-units-than-excluded-members", TOO_FEW,
        [with(OWN_SEVEN), less(OWN_SEVEN), less(OWN_NOTHING)], Matches("20240310T070000Z"), work 2
        => Fails(BudgetExceeded), "The first step costs 1. The second costs 2 although one member would settle it.";
    "a-settled-step-is-charged-in-full", FULL_CHARGE,
        [with(own(&["20240310T070000Z", "20240310T080000Z"], &[], 0)), less(OWN_SEVEN), less(OWN_NOTHING)], Next("20240310T060000Z"), work 6
        => Found("20240310T080000Z"), "Search 1, test of 07:00Z 2, search 1, test of 08:00Z 2.";
    "a-settled-step-is-charged-in-full-one-less", FULL_CHARGE,
        [with(own(&["20240310T070000Z", "20240310T080000Z"], &[], 0)), less(OWN_SEVEN), less(OWN_NOTHING)], Next("20240310T060000Z"), work 5
        => Fails(BudgetExceeded), "1 + 2 + 1 leaves 1 for the last test, which costs 2. A charge that stopped at the member with the start would be enough in one of the orders.";
    "an-inner-set-runs-out", TOO_FEW,
        [with(Set(&[with(utc("DTSTART:20240310T050000Z")), with(utc("DTSTART:20240310T060000Z")), with(SEVEN)])), with(EIGHT)], Matches("20240310T070000Z"), work 4
        => Fails(BudgetExceeded), "The outer step costs 2 and leaves 2. The step of the inner set costs 3.";
    "an-inner-set-has-enough", CHARGE,
        [with(Set(&[with(utc("DTSTART:20240310T050000Z")), with(utc("DTSTART:20240310T060000Z")), with(SEVEN)])), with(EIGHT)], Matches("20240310T070000Z"), work 8
        => Is(true), "The outer step leaves 6 for each of its members, and the inner one 3 for each of its own. A plan with one date reads at most that date, 1 unit.";
    "no-charge-for-a-search-at-the-end-of-the-window", WINDOW_ENDS,
        [with(OWN_SEVEN), with(OWN_NOTHING)], Between("20240310T060000Z", "20240310T070001Z", 9, None), work 2
        => Starts(&["20240310T070000Z"], None), "The one search costs 2 and leaves 0. Its start is in the last second of the window, so no search follows it, and no member is excluded.";
];

/// A Temporal plan, as the only member of a set. The orders are those of its
/// calendars.
pub const TEMPORAL: &[Case] = cases![
    "spec-calendar-fails-beside-a-start", SPEC,
        [with(Spec(NY, Policy::Strict, &[(2, 30), (3, 0)], &[]))], Matches("20240310T070000Z")
        => Fails(MissingTime), "03:00 EDT is 07:00Z, a start of one calendar. The missing 02:30 of the other counts: its first projection, 06:30Z, is before that cutoff, and its last, 07:30Z, is after it. Among the calendars an error wins.";
    "spec-label-at-the-start-of-another-calendar", SPEC_LABEL,
        [with(Spec(NY, Policy::Strict, &[(1, 15), (2, 15)], &[]))], Matches("20240310T061500Z")
        => Is(true), "01:15 EST is 06:15Z, a start of the spec and thus the cutoff. The missing 02:15 projects first to 06:15Z, which is not before it.";
    "spec-exclusion-label-at-a-start-of-the-spec", SPEC_EXCLUSION,
        [with(Spec(NY, Policy::Strict, &[(1, 15)], &[(2, 15), (4, 0)]))], Matches("20240310T061500Z")
        => Fails(MissingTime), "01:15 EST is 06:15Z. The missing 02:15 projects first to 06:15Z, and nothing of its calendar starts there. The other exclusion has 04:00 EDT, 08:00Z, so none has the start and one fails.";
    "spec-exclusion-label-beside-an-excluded-start", SPEC,
        [with(Spec(NY, Policy::Strict, &[(1, 15)], &[(2, 15), (1, 15)]))], Matches("20240310T061500Z")
        => Is(false), "The exclusion 02:15 fails at 06:15Z and the exclusion 01:15 has it.";
    "spec-exclusion-beside-a-failure", SPEC,
        [with(Spec(NY, Policy::Strict, &[(3, 0)], &[(2, 30), (3, 0)]))], Matches("20240310T070000Z")
        => Is(false), "One exclusion calendar has 07:00Z, which settles it. The other fails there.";
    "spec-exclusion-fails", SPEC,
        [with(Spec(NY, Policy::Strict, &[(3, 0)], &[(2, 30), (4, 0)]))], Matches("20240310T070000Z")
        => Fails(MissingTime), "No exclusion calendar has 07:00Z, and one fails there.";
    "spec-page-with-an-excluded-start", SPEC,
        [with(Spec(NY, Policy::Strict, &[(3, 0)], &[(2, 30), (3, 0)]))], Between("20240310T000000Z", "20240310T080000Z", 9, None)
        => Starts(&[], None), "07:00Z is the only candidate in the window, and it is excluded.";
    "spec-page-with-a-failing-calendar", SPEC,
        [with(Spec(NY, Policy::Strict, &[(2, 30), (3, 0)], &[]))], Between("20240310T000000Z", "20240310T080000Z", 9, None)
        => Fails(MissingTime), "The first search meets the missing 02:30.";
];

pub const ALL: [&[Case]; 8] = [
    MATCHES, FAULTS, STARTS, OVERLAPS, NESTED, OF_SERIES, BUDGET, TEMPORAL,
];
