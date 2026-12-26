//! The hand-derived assertions of `duration_periods.rs` again, with the evaluator in
//! the place of the model.
//!
//! That file asks `read`, `Plan`, `Source` and `Search` of its parent module. Here
//! each of these names is the evaluator, so every assertion and both properties run
//! against it as they stand, and a new one does too. Windows, pages, answers and
//! faults keep the types of the model, which only hold values.
use super::{at, end_of, engine_zone, fault, length, policy, Bounds, Overlapping, MANY, WORK};
use crate::*;
use occura::recurrence as engine;

#[allow(dead_code, clippy::duplicate_mod)]
#[path = "duration_periods.rs"]
mod by_hand;

#[derive(Debug)]
struct Fragment {
    text: String,
    schedule: engine::Schedule,
}

fn read(text: &str) -> Result<Fragment, Fault> {
    let schedule = engine::Schedule::parse(text).map_err(fault)?;
    let text = text.into();
    Ok(Fragment { text, schedule })
}

impl Fragment {
    /// The schedules have one DTSTART and no rule, so they are equal if their dates
    /// are.
    fn same_dates(&self, other: &Fragment) -> bool {
        self.schedule == other.schedule
    }

    fn compile(self, zone: &Zone, of: Policy) -> Result<Plan, Fault> {
        let compile = |of| match self.schedule.compile() {
            Err(engine::Error::MissingZone) => {
                let zone = engine_zone(&zone.name);
                self.schedule.compile_in(zone, policy(of))
            }
            utc => utc,
        };
        let plan = compile(of).map_err(fault)?;
        // Without the labels that an error policy rejects, "Labels that an error
        // policy rejects are left out" of a list.
        let listed = compile(Policy {
            gap: match of.gap {
                Gap::Reject => Gap::Skip,
                gap => gap,
            },
            fold: match of.fold {
                Fold::Reject => Fold::Skip,
                fold => fold,
            },
        });
        Ok(Plan {
            plan,
            listed: listed.map_err(fault)?,
            text: self.text,
            zone: zone.name.clone(),
            policy: of,
        })
    }
}

/// A DURATION value through [`engine::Length`]. No caller reads the flag.
fn duration(text: &str) -> Result<(Length, bool), Fault> {
    let length: engine::Length = text.parse().map_err(fault)?;
    let (days, seconds) = (length.days() as i64, length.seconds() as i64);
    Ok((Length::new(days, seconds), text.contains(['T', 't'])))
}

#[derive(Debug)]
struct Plan {
    plan: engine::Plan,
    listed: engine::Plan,
    text: String,
    zone: String,
    policy: Policy,
}

/// What a query read, measured from outside.
struct Search {
    lower: i64,
    tested: usize,
    rejected: usize,
}

/// The least budget that is enough. "An outcome other than BudgetExceeded under one
/// budget is the outcome under every larger one."
fn least<T>(ask: impl Fn(usize) -> Result<T, engine::Error>) -> usize {
    let enough = |work| !matches!(ask(work), Err(engine::Error::BudgetExceeded));
    let (mut below, mut most) = (0, 1 << 20);
    assert!(enough(most));
    while below < most {
        let middle = (below + most) / 2;
        match enough(middle) {
            true => most = middle,
            false => below = middle + 1,
        }
    }
    most
}

impl Plan {
    /// Starts that no rule gives: UTC dates beside a DTSTART that is excluded.
    fn from_starts(starts: impl IntoIterator<Item = i64>, zone: &Zone, of: Policy) -> Plan {
        let first = format!(";TZID={}:19000101T120000", zone.name);
        let mut text = format!("DTSTART{first}\nEXDATE{first}");
        for start in starts {
            text += &format!("\nRDATE:{}", shown(start));
        }
        read(&text).unwrap().compile(zone, of).unwrap()
    }

    fn attach(mut self, Length { days, seconds }: Length) -> Result<Plan, Fault> {
        let given = length((days, seconds));
        self.plan = self.plan.lasting(given).map_err(fault)?;
        self.listed = self.listed.lasting(given).map_err(fault)?;
        Ok(self)
    }

    fn query(&self, window: Window, after: Option<i64>, items: usize) -> (Answer, Option<Search>) {
        let answer = page(&self.plan, window, after, items);
        assert_eq!(after, None, "no test asks what a resumed query reads");
        let lower = self.lower(window);
        // "Starts cost what they cost in a query for starts over the same instants,
        // and each end computed costs one more unit."
        let bounds = bounds(window);
        let items = MANY;
        let ends = least(|work| {
            let limits = engine::Limits { work, items };
            self.plan.overlapping(bounds.engine(), limits)
        });
        let starts = least(|work| {
            let limits = engine::Limits { work, items };
            self.plan.between(at(lower)..at(window.to.ceil()), limits)
        });
        let tested = ends - starts;
        let hits = match &answer {
            Answer::Page(page) => page.items.len(),
            _ => 0,
        };
        let rejected = tested - hits;
        let search = Search {
            lower,
            tested,
            rejected,
        };
        (answer, Some(search))
    }

    /// Where the search of a window begins, from how far back a repeated label can
    /// fail a query. That takes the lengths of this plan with another rule: 01:30
    /// daily from November 1, 2025 in New York, with an end as late after it. On
    /// November 2 the label is 05:30Z and 06:30Z. A query fails if it begins at or
    /// before the second of these. The bound of `window` then follows from the formula
    /// of the profile. So this checks the reach and not where that query itself begins.
    fn lower(&self, window: Window) -> i64 {
        assert_eq!(self.zone, "America/New_York");
        let label = |line: &str| {
            let (_, value) = line.split_once(':').unwrap();
            instant(value)
        };
        let first = label(self.text.lines().next().unwrap());
        let start = instant("20251101T013000");
        let mut text = String::from("RRULE:FREQ=DAILY");
        for line in self.text.lines().filter(|line| !line.starts_with("RRULE")) {
            let (head, _) = line.split_once(':').unwrap();
            text += "\n";
            text += &match head.starts_with("DT") {
                true => format!("{head}:{}", &shown(label(line) - first + start)[..15]),
                false => line.to_string(),
            };
        }
        let of = Policy {
            fold: Fold::Reject,
            ..self.policy
        };
        let plan = read(&text).unwrap().compile(&zone(&self.zone), of).unwrap();
        let second = instant("20251102T063000Z");
        let fails = |t: i64| {
            let answer = page(&plan.plan, Window::whole(t, t + 1), None, MANY);
            let repeated = answer == Answer::Fails(Fault::RepeatedTime);
            assert!(repeated || matches!(answer, Answer::Page(_)), "{answer:?}");
            repeated
        };
        // The last window that fails. The next repeated label is a year later.
        let (mut last, mut answers) = (second, second + 300 * DAY);
        assert!(fails(last) && !fails(answers));
        while answers - last > 1 {
            let middle = (last + answers) / 2;
            match fails(middle) {
                true => last = middle,
                false => answers = middle,
            }
        }
        // min(ceil(a), floor(a) - reach + 1) is the second of the two there.
        let reach = last - second + 1;
        window.from.ceil().min(window.from.floor() - reach + 1)
    }

    /// By the queries for starts, with each end on its own. One that cannot be
    /// reported is after the last second.
    fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        let mut out = BTreeMap::new();
        let mut next = self.listed.next_at_or_after(at(FIRST), WORK);
        while let engine::Next::At(t) = next.unwrap() {
            let s = t.unix_seconds();
            if s >= until {
                break;
            }
            let end = match end_of(&self.listed, s) {
                Ok(end) => end.expect("a start has an end"),
                Err(Fault::OutOfRange) => LAST + 1,
                Err(other) => panic!("{other:?} at {}", shown(s)),
            };
            out.insert(s, end);
            next = self.listed.next(t, WORK);
        }
        out
    }
}

/// The window with its nanoseconds, which [`Bounded`] does not give away.
fn bounds(window: Window) -> Bounds {
    let parts = |bound: Bounded| {
        let whole = bound.floor();
        let (mut least, mut most) = (0, 999_999_999);
        while least < most {
            let middle = (least + most) / 2;
            match Bounded::at(whole, middle) < bound {
                true => least = middle + 1,
                false => most = middle,
            }
        }
        assert_eq!(Bounded::at(whole, least), bound);
        (whole, least)
    };
    Bounds {
        from: parts(window.from),
        to: parts(window.to),
    }
}

fn page(plan: &dyn Overlapping, window: Window, after: Option<i64>, items: usize) -> Answer {
    super::answer(&plan.page(bounds(window), after, items))
}

#[derive(Debug)]
enum Source {
    Plan(Box<Plan>),
    Set(Vec<(Side, Source)>),
}

impl From<Plan> for Source {
    fn from(plan: Plan) -> Source {
        Source::Plan(Box::new(plan))
    }
}

impl Source {
    fn plan(&self) -> &Plan {
        match self {
            Source::Plan(plan) => plan,
            Source::Set(_) => panic!("only the end of one start is asked of a set"),
        }
    }

    fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        self.plan().occurrences(until)
    }

    /// A set has no query for one end, so it is the page of one second.
    fn end_of(&self, s: i64) -> Result<Option<i64>, Answer> {
        let Source::Set(members) = self else {
            return end_of(&self.plan().plan, s).map_err(Answer::Fails);
        };
        let mut set = engine::RecurrenceSet::new();
        for (side, member) in members {
            let plan = member.plan().plan.clone();
            set = match side {
                Side::Include => set.include(plan),
                Side::Exclude => set.exclude(plan),
            };
        }
        match page(&set, Window::whole(s, s + 1), Some(s - 1), 1) {
            Answer::Page(page) => Ok(page.items.first().map(|item| item.1)),
            failure => Err(failure),
        }
    }

    fn query(&self, window: Window, after: Option<i64>, items: usize) -> Answer {
        page(&self.plan().plan, window, after, items)
    }

    /// The definition, over the occurrences that the queries for starts list.
    fn filtered(&self, window: Window, after: Option<i64>, items: usize) -> Answer {
        let all = self.occurrences(window.to.ceil()).into_iter();
        let met = |&(s, e): &(i64, i64)| after.is_none_or(|t| s > t) && window.meets(s, e);
        let mut hits: Vec<_> = all.filter(met).collect();
        let further = hits.len() > items;
        hits.truncate(items);
        if hits.iter().any(|hit| hit.1 > LAST) {
            return Answer::Fails(Fault::OutOfRange);
        }
        let more = hits.last().map(|hit| hit.0).filter(|_| further);
        Answer::Page(Page { items: hits, more })
    }
}
