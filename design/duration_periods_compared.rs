//! Generated events with periods and with UTC values on a zoned start: the evaluator
//! against the independent model.
//!
//! An event comes from the generator of `durations.rs`, near a change of its zone and
//! under any of the 25 policies. It gets up to five more dates, which often share an
//! instant with a start or with each other. Every answer agrees. See "Periods and UTC
//! values, compared" in docs/testing.md.
use super::*;
use prop::sample::Index;

const SEED: u64 = 0x168_2026_1225;

// ---------------------------------------------------------------- generated dates

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Period,
    Plain,
    Exdate,
}

/// Where a date is.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// Quarter hours from the change.
    Near(i64),
    /// At a start of the event as it was.
    Start(Index),
    /// At a date that was added before this one.
    Again(Index),
    /// Days and quarter hours before the change.
    Before(i64, i64),
}

/// The end of a period.
#[derive(Clone, Copy, Debug)]
enum Finish {
    /// A date-time so many quarter hours later on the clock. Some are not later.
    Label(i64),
    /// A date-time so many quarter hours from the change.
    Near(i64),
    /// Days and quarter hours.
    Length(i64, i64),
}

#[derive(Clone, Copy, Debug)]
struct Added {
    kind: Kind,
    place: Place,
    finish: Finish,
    /// Written in UTC if the start has a TZID.
    utc: bool,
    /// Before DTSTART, and not after the rest.
    front: bool,
    /// On the line of the value before it, if that has the same parameters.
    joined: bool,
}

fn added() -> impl Strategy<Value = Added> {
    let kind = prop_oneof![
        5 => Just(Kind::Period),
        1 => Just(Kind::Plain),
        2 => Just(Kind::Exdate),
    ];
    let index = any::<Index>;
    let place = prop_oneof![
        4 => (-400..=480i64).prop_map(Place::Near),
        3 => index().prop_map(Place::Start),
        4 => index().prop_map(Place::Again),
        2 => (4..=400i64, 0..96i64).prop_map(|(days, quarters)| Place::Before(days, quarters)),
    ];
    // The last two are the longest length and one that is a day too long.
    let days = prop_oneof![
        60 => 0..=4i64,
        20 => prop::sample::select(vec![5i64, 7, 14, 30, 100, 366, 401]),
        1 => Just(3_652_058i64),
        1 => Just(3_652_059i64),
    ];
    let finish = prop_oneof![
        3 => (-1..=300i64).prop_map(Finish::Label),
        3 => (-400..=480i64).prop_map(Finish::Near),
        5 => (days, 0..=100i64).prop_map(|(days, quarters)| Finish::Length(days, quarters)),
        2 => (1..=4i64).prop_map(|days| Finish::Length(days, 0)),
    ];
    let flags = (any::<bool>(), prop::bool::weighted(0.2), any::<bool>());
    (kind, place, finish, flags).prop_map(|(kind, place, finish, (utc, front, joined))| Added {
        kind,
        place,
        finish,
        utc,
        front,
        joined,
    })
}

/// One date as it was written.
#[derive(Clone, Debug)]
struct Written {
    kind: Kind,
    label: i64,
    utc: bool,
}

impl Written {
    /// The instants that it names.
    fn instants(&self, g: &Generated) -> Vec<i64> {
        match self.utc {
            true => vec![self.label],
            false => zone(g.zone)
                .resolve(self.label, g.policy)
                .unwrap_or_default(),
        }
    }
}

/// An event with its dates.
#[derive(Clone, Debug)]
struct Event {
    g: Generated,
    /// The event before the dates.
    base: Generated,
    /// The event with each period as a plain RDATE, and without DTEND and DURATION.
    /// It has the same starts.
    bare: String,
    dates: Vec<Written>,
}

/// The value and the parameters of DTSTART, which is the first line.
fn start_of(text: &str) -> (&str, &str) {
    let line = text.lines().next().unwrap();
    let (head, value) = line.split_once(':').unwrap();
    (value, &head["DTSTART".len()..])
}

impl Event {
    fn new(base: Generated, added: &[Added]) -> Event {
        let (value, parameters) = start_of(&base.text);
        let zoned = parameters.contains("TZID");
        let in_utc = value.ends_with('Z');
        let own = zone(base.zone);
        let starts: Vec<i64> = match modelled(&base.text, base.zone, base.policy) {
            Err(_) => vec![],
            Ok(plan) => {
                let until = (base.near + 5 * DAY).min(LAST + 1);
                let starts = Source::from(plan).occurrences(until).into_keys();
                starts
                    .filter(|s| (s - base.near).abs() <= 5 * DAY)
                    .collect()
            }
        };
        let mut instants = Vec::new();
        let mut dates = Vec::new();
        // Before DTSTART and after the rest, each with and without the ends.
        let mut front: Vec<(String, String, String)> = Vec::new();
        let mut back = front.clone();
        for one in added {
            let picked = |index: Index, from: &[i64]| match from {
                [] => base.near,
                from => *index.get(from),
            };
            let t = match one.place {
                Place::Near(quarters) => base.near + quarters * 900,
                Place::Start(index) => picked(index, &starts),
                Place::Again(index) => picked(index, &instants),
                Place::Before(days, quarters) => base.near - days * DAY - quarters * 900,
            };
            let t = t.clamp(model::FIRST, LAST);
            instants.push(t);
            // On a DATE event every one of them has another basis.
            let utc = in_utc || zoned && one.utc;
            let written = |t: i64| if utc { t } else { t + own.offset(t) };
            let text = |label: i64| {
                let label = label.clamp(model::FIRST, LAST);
                shown(label)[..if utc { 16 } else { 15 }].to_string()
            };
            let label = written(t).clamp(model::FIRST, LAST);
            dates.push(Written {
                kind: one.kind,
                label,
                utc,
            });
            let end = match one.finish {
                Finish::Label(quarters) => text(label + quarters * 900),
                Finish::Near(quarters) => text(written(base.near + quarters * 900)),
                Finish::Length(0, 0) => "PT1S".into(),
                Finish::Length(days, 0) if days % 7 == 0 => format!("P{}W", days / 7),
                Finish::Length(days, 0) => format!("P{days}D"),
                Finish::Length(0, quarters) => format!("PT{}M", quarters * 15),
                Finish::Length(days, quarters) => {
                    format!("P{days}DT{}H{}M", quarters / 4, quarters % 4 * 15)
                }
            };
            let named = if zoned && !utc { parameters } else { "" };
            let (head, bare) = match one.kind {
                Kind::Period => ("RDATE;VALUE=PERIOD", "RDATE"),
                Kind::Plain => ("RDATE", "RDATE"),
                Kind::Exdate => ("EXDATE", "EXDATE"),
            };
            let start = text(label);
            let whole = match one.kind {
                Kind::Period => format!("{start}/{end}"),
                _ => start.clone(),
            };
            let lines = if one.front { &mut front } else { &mut back };
            let head = format!("{head}{named}:");
            match lines.last_mut() {
                Some((last, values, starts)) if one.joined && last.starts_with(&head) => {
                    *values += &format!(",{whole}");
                    *starts += &format!(",{start}");
                }
                _ => lines.push((head, whole, format!("{bare}{named}:{start}"))),
            }
        }
        let whole = |lines: &[(String, String, String)]| -> Vec<String> {
            let line = |(head, values, _): &(String, String, String)| format!("{head}{values}");
            lines.iter().map(line).collect()
        };
        let starts = |lines: &[(String, String, String)]| -> Vec<String> {
            lines.iter().map(|line| line.2.clone()).collect()
        };
        let kept = |line: &&str| !line.starts_with("DTEND") && !line.starts_with("DURATION");
        let plain: Vec<_> = base.text.lines().filter(kept).map(String::from).collect();
        let bare = [starts(&front), plain, starts(&back)].concat().join("\n");
        let text = [whole(&front), vec![base.text.clone()], whole(&back)];
        let text = text.concat().join("\n");
        let g = Generated {
            text,
            ..base.clone()
        };
        Event {
            g,
            base,
            bare,
            dates,
        }
    }

    /// Both sides, if the event compiles, with a length attached where both take it.
    fn both(&self, more: Option<(i64, i64)>) -> Option<(ModelPlan, Plan)> {
        super::both(&self.g, more)
    }

    fn has_rule(&self) -> bool {
        self.g.text.contains("RRULE")
    }

    /// Whether the rule has a last start.
    fn ends(&self) -> bool {
        !self.has_rule()
            || ["COUNT=", "UNTIL="]
                .iter()
                .any(|of| self.g.text.contains(of))
    }

    fn is_date(&self) -> bool {
        self.g.text.contains("DTSTART;VALUE=DATE")
    }

    /// Counts the situations that this file is about, so that none can vanish.
    fn count_situations(&self, source: &Source, tally: &Tally) {
        let named = |kind: Kind, utc: Option<bool>| -> Vec<i64> {
            let dates = self.dates.iter();
            let dates = dates.filter(|d| d.kind == kind && utc.is_none_or(|utc| d.utc == utc));
            dates.flat_map(|date| date.instants(&self.g)).collect()
        };
        let periods = named(Kind::Period, None);
        let excluded = named(Kind::Exdate, None);
        let base = modelled(&self.base.text, self.g.zone, self.g.policy).unwrap();
        let base = Source::from(base).occurrences((self.g.near + 6 * DAY).min(LAST + 1));
        let all = source.occurrences((self.g.near + 6 * DAY).min(LAST + 1));
        let zoned = self.g.text.contains("DTSTART;TZID=");
        let far = self.g.near - 5 * DAY;
        let see = |what, is: bool| tally.add(what, usize::from(is));
        see("events with a period", !periods.is_empty());
        see(
            "events, a period at a start of the event",
            periods.iter().any(|s| base.contains_key(s)),
        );
        see(
            "events, two periods at one start",
            periods.iter().collect::<BTreeSet<_>>().len() < periods.len(),
        );
        see(
            "events, a period at an excluded start",
            periods.iter().any(|s| excluded.contains(s)),
        );
        let utc = named(Kind::Exdate, Some(true));
        see(
            "events, a UTC EXDATE at a zoned period",
            zoned && {
                let mut periods = named(Kind::Period, Some(false)).into_iter();
                periods.any(|s| utc.contains(&s))
            },
        );
        see(
            "events, a UTC date on a zoned start",
            zoned && self.dates.iter().any(|date| date.utc),
        );
        see(
            "events, a long period that reaches the change",
            periods
                .iter()
                .any(|s| *s < far && all.get(s).is_some_and(|&e| e > far)),
        );
        let shorter = |s: &i64| all.get(s).zip(base.get(s)).is_some_and(|(e, own)| e < own);
        see(
            "events, a period shorter than the event",
            periods.iter().any(shorter),
        );
    }
}

fn event(base: impl Strategy<Value = Generated>) -> impl Strategy<Value = Event> {
    let until = prop::option::weighted(0.15, offsets());
    let dates = prop::collection::vec(added(), 1..=5);
    (base, until, dates).prop_map(|(mut base, until, added)| {
        if let Some(until) = until {
            with_until(&mut base, until);
        }
        Event::new(base, &added)
    })
}

// ---------------------------------------------------------------- queries for starts

/// The starts of an event by the model, for `next`, `between` and `resume`. This
/// uses only its overlap query. Without lengths that is a query for starts: "a
/// missing or repeated start label fails the query exactly when it would fail a
/// `between` query for starts".
struct Starts {
    source: Source,
    all: Vec<i64>,
    /// Nothing follows the last one.
    complete: bool,
    /// What `next` answers after the last one.
    nothing: Next,
}

impl Starts {
    fn new(event: &Event) -> Starts {
        let plan = modelled(&event.bare, event.g.zone, event.g.policy).unwrap();
        let source = Source::from(plan);
        // The next start of a weekly rule is within eight days.
        let until = event.g.near + 20 * DAY;
        let complete = event.ends() || until > LAST;
        let until = if complete { LAST + 1 } else { until };
        let all: Vec<i64> = source.occurrences(until).into_keys().collect();
        // "When a plan without an RRULE holds no dates at all".
        let nothing = match all.is_empty() && !event.has_rule() {
            true => Next::KnownEmpty,
            false => Next::Exhausted,
        };
        Starts {
            source,
            all,
            complete,
            nothing,
        }
    }

    /// `next` after an instant. A rejected label fails it if it begins before the
    /// answer and ends after the cursor. None if the answer is not known here.
    fn next(&self, after: i64) -> Option<Result<Next, Fault>> {
        let next = self.all.iter().copied().find(|&s| s > after);
        let failure = |answer: Answer| match answer {
            Answer::Fails(fault) => Some(fault),
            Answer::Page(page) => {
                assert_eq!(page.items, []);
                None
            }
            other => panic!("a plan leaves nothing open: {other:?}"),
        };
        let failed = match next {
            // Its cutoff is the start itself, as for `matches`.
            Some(s) if s == after + 1 => self.source.end_of(s).err().and_then(failure),
            None if !self.complete => return None,
            None if after == LAST => None,
            next => {
                let to = next.map_or(model::Bounded::at(LAST, 1), |s| model::Bounded::at(s, 0));
                let from = model::Bounded::at(after + 1, 0);
                failure(self.source.query(model::Window { from, to }, None, 1))
            }
        };
        Some(match (failed, next) {
            (Some(fault), _) => Err(fault),
            (None, Some(s)) => Ok(Next::At(at(s))),
            (None, None) if self.nothing == Next::KnownEmpty => Ok(Next::KnownEmpty),
            (None, None) => Ok(Next::Exhausted),
        })
    }

    fn check_next(&self, plan: &Plan, after: i64, tally: &Tally) {
        let Some(want) = self.next(after) else {
            return tally.add("next, answer not listed", 1);
        };
        let got = plan.next(at(after), WORK).map_err(fault);
        assert_eq!(got, want, "next: evaluator, then model, {}", shown(after));
        tally.add(
            match got {
                Ok(Next::At(_)) => "next, starts that agree",
                Ok(Next::Exhausted) => "next, Exhausted that agree",
                Ok(Next::KnownEmpty) => "next, KnownEmpty that agree",
                Err(_) => "next, rejected labels that agree",
            },
            1,
        );
    }

    /// Pages of `between` and `resume`, up to [`PAGES`], and one page of everything.
    fn check_between(&self, plan: &Plan, window: Bounds, items: usize, tally: &Tally) {
        let whole = model::Window::whole(window.from.0, window.to.0);
        let range = at(window.from.0)..at(window.to.0);
        let ask = |after: Option<i64>, items| {
            let limits = Limits { work: WORK, items };
            let got = match after {
                None => plan.between(range.clone(), limits),
                Some(last) => plan.resume(range.clone(), at(last), limits),
            };
            let got = got.map_err(fault).map(|page| {
                let items = page.items.iter().map(|t| t.unix_seconds());
                model::Page {
                    items: items.map(|s| (s, s)).collect(),
                    more: page.more.map(|t| t.unix_seconds()),
                }
            });
            let want = self.source.query(whole, after, items);
            assert_eq!(
                answer(&got),
                want,
                "starts: evaluator, then model: {items} items of {window:?} after {after:?}"
            );
            let kind = match &got {
                Ok(_) => "pages of starts that agree",
                Err(_) => "pages of starts, rejected labels that agree",
            };
            tally.add(kind, 1);
            got.ok().and_then(|page| page.more)
        };
        let mut after = None;
        for _ in 0..PAGES {
            after = ask(after, items);
            if after.is_none() {
                break;
            }
        }
        ask(None, MANY);
    }
}

// ---------------------------------------------------------------- joined pages

/// All pages of a window against one call.
fn check_joined(plan: &dyn Overlapping, window: Bounds, items: usize, tally: &Tally) {
    let whole = plan.page(window, None, MANY);
    // At most about ten pages.
    let items = whole
        .as_ref()
        .map_or(items, |page| items.max(page.items.len() / 9));
    let (mut joined, mut after) = (Vec::new(), None);
    let joined = loop {
        match plan.page(window, after, items) {
            Ok(page) => {
                joined.extend(page.items);
                after = page.more;
                if after.is_none() {
                    break Ok(model::Page {
                        items: joined,
                        more: None,
                    });
                }
            }
            Err(fault) => break Err(fault),
        }
    };
    assert_eq!(joined, whole, "pages of {items}, then one of {window:?}");
    tally.add("joined pages that equal one call", 1);
}

// ---------------------------------------------------------------- the comparisons

#[test]
fn events_with_periods_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(6_000, SEED),
        file!(),
        || {
            let shapes = prop::collection::vec(shape(), 4);
            let others = prop::collection::vec(offsets(), 4);
            (event(generated()), attached(), others, shapes)
        },
        |(event, more, others, shapes)| {
            let g = &event.g;
            let Some((ours, theirs)) = event.both(more) else {
                let mixed = compile(&g.text, g.zone, g.policy).err()
                    == Some(Error::Unsupported(Reason::MixedTimeBases));
                assert_eq!(
                    event.is_date(),
                    mixed,
                    "a DATE event refuses every date-time"
                );
                return tally.add(
                    match mixed {
                        true => "DATE events refused by both",
                        false => "events refused by both",
                    },
                    1,
                );
            };
            let source = Source::from(ours);
            event.count_situations(&source, &tally);
            for &shape in &shapes {
                check_window(&theirs, &source, shape, g.near, &tally);
            }
            let all = source.occurrences((g.near + 6 * DAY).min(LAST + 1));
            let windows = shapes.iter().map(|shape| shape.window(g.near, &all));
            let windows: Vec<_> = windows.collect();
            for (window, shape) in windows.iter().zip(&shapes) {
                check_joined(&theirs, *window, shape.items, &tally);
            }

            let mut asked = probes(g, &source);
            let others = others.iter().map(|&(offset, _)| g.near + offset);
            asked.extend(others.map(|t| t.clamp(model::FIRST + 1, LAST)));
            let dates = event.dates.iter().flat_map(|date| date.instants(g));
            let dates: Vec<i64> = dates.flat_map(|t| [t - 1, t, t + 1]).collect();
            asked.extend(dates.iter().filter(|t| (model::FIRST..=LAST).contains(*t)));
            asked.sort_unstable();
            asked.dedup();
            let starts = Starts::new(&event);
            for &t in &asked {
                let end = check_end(&theirs, &source, t);
                let member = match end {
                    Ok(end) => Ok(end.is_some()),
                    Err(Fault::OutOfRange) => Ok(true),
                    Err(fault) => Err(fault),
                };
                let got = theirs.matches(at(t), WORK).map_err(fault);
                assert_eq!(got, member, "matches: evaluator, then model, {}", shown(t));
                tally.add(
                    match end {
                        Ok(Some(_)) => "instants with an end",
                        Ok(None) => "instants without a start",
                        Err(Fault::OutOfRange) => "instants with an end out of range",
                        Err(_) => "instants with a rejected label",
                    },
                    1,
                );
                starts.check_next(&theirs, t, &tally);
            }
            for (window, shape) in windows.iter().zip(&shapes).take(2) {
                if window.from.0 < window.to.0 {
                    starts.check_between(&theirs, *window, shape.items, &tally);
                }
            }
            tally.add("events", 1);
        },
    );
    tally.check(&[
        ("DATE events refused by both", 1_537),
        ("empty pages that agree", 3_332),
        ("ends out of range that agree", 860),
        ("events", 3_320),
        ("events refused by both", 1_143),
        ("events with a period", 2_827),
        ("events, a UTC EXDATE at a zoned period", 55),
        ("events, a UTC date on a zoned start", 796),
        ("events, a long period that reaches the change", 268),
        ("events, a period at a start of the event", 1_219),
        ("events, a period at an excluded start", 615),
        ("events, a period shorter than the event", 234),
        ("events, two periods at one start", 744),
        ("instants with a rejected label", 1_882),
        ("instants with an end", 25_504),
        ("instants with an end out of range", 578),
        ("instants without a start", 78_549),
        ("joined pages that equal one call", 13_280),
        ("next, Exhausted that agree", 6_253),
        ("next, KnownEmpty that agree", 267),
        ("next, rejected labels that agree", 2_094),
        ("next, starts that agree", 97_899),
        ("page queries", 55_180),
        ("pages of starts that agree", 23_017),
        ("pages of starts, rejected labels that agree", 262),
        ("pages with items that agree", 48_748),
        ("refused cursors that agree", 1_628),
        ("rejected labels that agree", 612),
    ]);
}

/// Gives a rule without an end an UNTIL after every window here. A set whose
/// exclusions remove every start would search to the year 9999.
fn ending(g: &mut Generated) {
    let endless = |line: &str| line.starts_with("RRULE:") && !line.contains("COUNT=");
    if g.text.lines().any(endless) {
        with_until(g, (30 * DAY, 0));
    }
}

/// A set that excludes what it includes has no start. Without an end in the rule the
/// search for one goes on to the year 9999, or until the budget is spent.
#[test]
fn an_exclusion_that_removes_every_start() {
    let policy = model::PRE_TRANSITION;
    let zone = "America/New_York";
    let set = |start: &str| {
        let text = format!("DTSTART;TZID={zone}:{start}\nRRULE:FREQ=DAILY");
        let ours = || Source::from(modelled(&text, zone, policy).unwrap());
        let theirs = || compile(&text, zone, policy).unwrap();
        let members = vec![(Side::Include, ours()), (Side::Exclude, ours())];
        let set = RecurrenceSet::new().include(theirs()).exclude(theirs());
        (Source::Set(members), set)
    };
    let check = |start: &str, near: &str| {
        let (source, set) = set(start);
        let near = instant(near);
        let window = Bounds {
            from: (near - 5 * DAY, 0),
            to: (near + 5 * DAY, 0),
        };
        let page = check_page(&set, &source, window, None, MANY).unwrap();
        assert_eq!((page.items.len(), page.more), (0, None));
        assert_eq!(check_match(&set, &source, near), Ok(false));
        (source, set, near)
    };
    // The year 9999 is near enough to reach.
    let (source, set, near) = check("99991201T120000", "99991210T170000Z");
    assert_eq!(source.next(near), Ok(None));
    assert_eq!(set.next(at(near), WORK), Ok(Next::Exhausted));
    // From 2024 the budget ends the search. No model counts work.
    let (_, set, near) = check("20240301T120000", "20240310T160000Z");
    assert_eq!(set.next(at(near), 10_000), Err(Error::BudgetExceeded));
}

/// Three such events around one change in a set, or two of them in a set of their own.
/// One is included, and each other one is included or excluded.
#[test]
fn sets_with_periods_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(2_500, SEED),
        file!(),
        || {
            // The three share a change and often a start.
            let dates = || prop::collection::vec(added(), 0..=3);
            let three = (neighbours(), [dates(), dates(), dates()]);
            let three = three.prop_map(|(three, dates)| {
                let mut dates = dates.into_iter();
                three.map(|mut base| {
                    ending(&mut base);
                    let dates = dates.next().unwrap();
                    // A DATE event refuses them, and has its place in a set without.
                    let date = start_of(&base.text).1.contains("DATE");
                    Event::new(base, if date { &[] } else { &dates })
                })
            });
            let shapes = prop::collection::vec(shape(), 3);
            let sides = (any::<[bool; 2]>(), prop::bool::weighted(0.2));
            (three, sides, shapes)
        },
        |(three, (included, nested), shapes)| {
            let [Some(p), Some(q), Some(r)] = [0, 1, 2].map(|i| three[i].both(None)) else {
                return tally.add("sets with a member not compiled", 1);
            };
            let side = |included| match included {
                true => Side::Include,
                false => Side::Exclude,
            };
            let set_of = |members: Vec<(Side, (ModelPlan, Plan))>| {
                let mut set = RecurrenceSet::new();
                let mut sources = Vec::new();
                for (side, (ours, theirs)) in members {
                    set = match side {
                        Side::Include => set.include(theirs),
                        Side::Exclude => set.exclude(theirs),
                    };
                    sources.push((side, Source::from(ours)));
                }
                (sources, set)
            };
            let (source, set) = if nested {
                let (inner, theirs) = set_of(vec![(Side::Include, q), (side(included[1]), r)]);
                let (mut members, set) = set_of(vec![(Side::Include, p)]);
                members.push((side(included[0]), Source::Set(inner)));
                let set = match included[0] {
                    true => set.include(theirs),
                    false => set.exclude(theirs),
                };
                (Source::Set(members), set)
            } else {
                let [b, c] = included.map(side);
                let (members, set) = set_of(vec![(Side::Include, p), (b, q), (c, r)]);
                (Source::Set(members), set)
            };
            let near = three[0].g.near;
            let all = source.occurrences((near + 6 * DAY).min(LAST + 1));
            for shape in shapes {
                check_window(&set, &source, shape, near, &tally);
                let window = shape.window(near, &all);
                check_joined(&set, window, shape.items, &tally);
            }
            let dates = |event: &Event| -> Vec<i64> {
                let dates = event.dates.iter().flat_map(|date| date.instants(&event.g));
                dates.collect()
            };
            let mut asked: Vec<i64> = three.iter().flat_map(dates).collect();
            asked.extend(probes(&three[0].g, &source).into_iter().step_by(2));
            asked.sort_unstable();
            asked.dedup();
            // Where no policy rejects a label, the starts are known without a query of
            // the model.
            let rejects = |event: &Event| {
                let of = event.g.policy;
                matches!(of.gap, model::Gap::Reject) || matches!(of.fold, Fold::Reject)
            };
            let strict = three.iter().any(rejects);
            for t in asked {
                tally.add("instants", 1);
                match check_match(&set, &source, t) {
                    Err(_) => tally.add("instants, rejected labels that agree", 1),
                    Ok(true) => tally.add("instants, starts that agree", 1),
                    Ok(false) => {}
                }
                if strict {
                    let got = set.next(at(t), WORK).map_err(fault);
                    let want = match source.next(t) {
                        Ok(Some(s)) => Ok(Next::At(at(s))),
                        Ok(None) => Ok(set.next(at(LAST), WORK).unwrap()),
                        Err(Answer::Fails(fault)) => Err(fault),
                        Err(answer) => panic!("{answer:?}"),
                    };
                    assert_eq!(got, want, "next: evaluator, then model, {}", shown(t));
                    tally.add("next, under a policy that rejects labels", 1);
                } else if let Some((&s, _)) = all.range(t + 1..).next() {
                    assert_eq!(set.next(at(t), WORK), Ok(Next::At(at(s))), "{}", shown(t));
                    tally.add("next, starts that agree", 1);
                }
            }
            let to = (near + 6 * DAY).min(LAST);
            let from = (near - 6 * DAY).max(model::FIRST);
            let limits = Limits {
                work: WORK,
                items: MANY,
            };
            let page = set.between(at(from)..at(to), limits).map_err(fault);
            if strict {
                let window = model::Window::whole(from, to);
                let got = page.map(|page| {
                    let starts = page.items.iter().map(|t| t.unix_seconds());
                    model::Page {
                        items: starts.map(|s| (s, s)).collect(),
                        more: page.more.map(|t| t.unix_seconds()),
                    }
                });
                let want = source.between(window, None, MANY);
                assert_eq!(answer(&got), want, "starts: evaluator, then model");
                tally.add("pages of starts, under a policy that rejects labels", 1);
            } else {
                let starts = all.range(from..to).map(|(&s, _)| at(s));
                assert_eq!(page.unwrap().items, starts.collect::<Vec<_>>());
                tally.add("pages of starts that agree", 1);
            }
            tally.add(if nested { "sets in a set" } else { "sets" }, 1);
        },
    );
    tally.check(&[
        ("empty pages that agree", 1_095),
        ("ends out of range that agree", 294),
        ("instants", 27_348),
        ("instants, rejected labels that agree", 1_038),
        ("instants, starts that agree", 8_090),
        ("joined pages that equal one call", 4_833),
        ("next, starts that agree", 7_269),
        ("next, under a policy that rejects labels", 19_733),
        ("page queries", 22_150),
        ("pages of starts that agree", 438),
        ("pages of starts, under a policy that rejects labels", 1_173),
        ("pages with items that agree", 19_556),
        ("refused cursors that agree", 580),
        ("rejected labels that agree", 625),
        ("sets", 1_304),
        ("sets in a set", 307),
        ("sets with a member not compiled", 889),
    ]);
}

// ---------------------------------------------------------------- faults

/// A value of a line with dates. Zoned and floating ones look alike.
const DATES: [&str; 12] = [
    "20240604T120000",
    "20240604T120000",
    "20240604T160000Z",
    "20240604T160000Z",
    // Missing and repeated in New York.
    "20240310T023000",
    "20241103T013000",
    "20240604",
    "20240604T120060",
    "20240604T160060Z",
    "20240631T120000",
    "20240604T1200",
    "x",
];

/// What follows the start of a period. The first of these are good for one of
/// [`DATES`] at least.
const ENDS: [&str; 24] = [
    "/PT1H",
    "/PT1H",
    "/P1D",
    "/+p1w",
    "/20240604T130000",
    "/20240604T130000",
    "/20240604T170000Z",
    "/20240604T170000Z",
    "/20241103T013000",
    "/20250309T023000",
    "/P3652058D",
    "/P3652059D",
    // Not later than one of the starts, or than any.
    "/20240310T031500",
    "/20240604T160000Z",
    "/20240604T120000",
    "/PT0S",
    "/-PT1H",
    "/P1W2D",
    "/20240605",
    "/20240604T130060",
    "/20240604T170060Z",
    "/",
    "/PT1H/PT1H",
    "",
];

const NY: &str = "TZID=America/New_York";

/// "Each has its own fault where it is read": the reason of the first bad parameter of
/// an RDATE or EXDATE that is `Invalid`, and `Err` if it is `Unsupported`. "TZID
/// together with VALUE=DATE is Invalid(DateParameters)", "after every parameter".
fn bad_parameter(name: &str, parameters: &[&str]) -> Result<Option<Reason>, ()> {
    let mut names = Vec::new();
    for parameter in parameters {
        let Some((name_of, value)) = parameter.split_once('=') else {
            return Ok(Some(Reason::Parameter));
        };
        if value.is_empty() {
            return Ok(Some(Reason::EmptyParameter));
        }
        if name_of == "X-A" {
            return Err(());
        }
        if names.contains(&name_of) {
            return Ok(Some(Reason::DuplicateParameter));
        }
        names.push(name_of);
        if value == "TEXT" || value == "PERIOD" && name == "EXDATE" {
            return Err(());
        }
    }
    let both = names.contains(&"TZID") && parameters.contains(&"VALUE=DATE");
    Ok(both.then_some(Reason::DateParameters))
}

/// The reason that the profile names for the first fault of a line that is
/// `Invalid`: a bad parameter, or a `Z` on a line with TZID "before its seconds are
/// read". None if it names none for the first fault.
fn named(line: &str) -> Option<Reason> {
    let (head, values) = line.split_once(':').unwrap();
    let mut head = head.split(';');
    let name = head.next().unwrap();
    let parameters: Vec<_> = head.collect();
    if let Some(reason) = bad_parameter(name, &parameters).ok()? {
        return Some(reason);
    }
    let zoned = parameters.iter().any(|p| p.starts_with("TZID"));
    let period = parameters.contains(&"VALUE=PERIOD");
    if !zoned {
        return None;
    }
    // The values up to the first that is no good label. A period without a `/` has a
    // fault of its own first.
    for value in values.split(',') {
        if period != value.contains('/') {
            return None;
        }
        for time in value
            .split('/')
            .filter(|time| !time.starts_with(['P', '+', '-']))
        {
            if time.ends_with('Z') {
                return Some(Reason::DateParameters);
            }
            let digits = time.len() == 15 && !time.ends_with("60") && !time.contains("0631");
            if !digits {
                return None;
            }
        }
        let bad = ["PT0S", "-PT1H", "P1W2D", "PT1H/PT1H"];
        if bad.iter().any(|bad| value.ends_with(bad)) {
            return None;
        }
    }
    None
}

/// One line with up to three dates, or with periods.
fn line() -> impl Strategy<Value = String> {
    let parameters = vec![
        NY,
        NY,
        "TZID=Europe/Berlin",
        "VALUE=PERIOD",
        "VALUE=DATE",
        "VALUE=DATE-TIME",
        "VALUE=TEXT",
        "X-A=1",
        "TZID=",
        "X-A",
    ];
    let names = prop::sample::select(vec!["RDATE", "RDATE", "EXDATE"]);
    // Mostly those of a good line, and now and then any.
    let good = (names.clone(), any::<bool>(), any::<bool>()).prop_map(|(name, zoned, period)| {
        let zoned = zoned.then_some(NY);
        let period = (period && name == "RDATE").then_some("VALUE=PERIOD");
        (name, zoned.into_iter().chain(period).collect::<Vec<_>>())
    });
    let odd = (
        names,
        prop::collection::vec(prop::sample::select(parameters), 0..=3),
    );
    let head = prop_oneof![6 => good, 1 => odd];
    let any_value = (
        prop::sample::select(DATES.to_vec()),
        prop::sample::select(ENDS.to_vec()),
        // Whether the form is that of the other kind of line.
        prop::bool::weighted(0.1),
    );
    // Most values fit their line: a start on the clock or in UTC, and an end for each.
    let zoned = [DATES[0], DATES[0], DATES[0], DATES[4], DATES[5]].to_vec();
    let good_value = (
        prop::sample::select(zoned),
        prop::sample::select(
            ENDS[..6]
                .iter()
                .chain(&ENDS[8..12])
                .copied()
                .collect::<Vec<_>>(),
        ),
        prop::sample::select(vec!["/PT1H", "/P1D", "/P3652058D", "/20240604T170000Z"]),
    );
    let value = (prop::bool::weighted(0.85), good_value, any_value);
    let values = prop::collection::vec(value, 1..=3);
    (head, values).prop_map(|((name, parameters), values)| {
        let period = parameters.contains(&"VALUE=PERIOD");
        let zoned = parameters.contains(&NY);
        let values = values.into_iter().map(
            |(fits, (label, end, utc_end), (any_date, any_end, other))| {
                let (date, end, other): (&str, &str, bool) = match (fits, zoned) {
                    (true, true) => (label, end, false),
                    (true, false) => (DATES[2], utc_end, false),
                    (false, _) => (any_date, any_end, other),
                };
                match period != other {
                    true => format!("{date}{end}"),
                    false => date.to_string(),
                }
            },
        );
        let values: Vec<_> = values.collect();
        let head: Vec<_> = [name].into_iter().chain(parameters).collect();
        format!("{}:{}", head.join(";"), values.join(","))
    })
}

/// Lines with dates and periods, good and faulty, in any order around DTSTART: which
/// fault is reported, with its reason where the profile names one.
#[test]
fn faults_of_dates_and_periods_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(20_000, SEED),
        file!(),
        || {
            let start = prop::sample::select(vec![
                "DTSTART;TZID=America/New_York:20240603T120000",
                "DTSTART;TZID=America/New_York:20240603T120000",
                "DTSTART;TZID=America/New_York:20240603T120000",
                "DTSTART:20240603T160000Z",
                "DTSTART:20240603T120000",
                "DTSTART;VALUE=DATE:20240603",
            ]);
            let start = prop::option::weighted(0.97, start);
            // Later faults, to see what comes first.
            let other = prop::option::weighted(
                0.3,
                prop::sample::select(vec![
                    "DURATION:PT1H",
                    "DURATION:PT0S",
                    "DURATION:P3652059D",
                    "DTEND;TZID=America/New_York:20240603T130000",
                    "DTEND;TZID=America/New_York:20240603T110000",
                    "DTEND;TZID=America/New_York:20250309T023000",
                    "DTEND:20240603T170000Z",
                    "RRULE:FREQ=DAILY;COUNT=2",
                    "RRULE:FREQ=DAILY;COUNT=2;BYHOUR=1",
                    "RRULE:FREQ=x",
                ]),
            );
            let lines = prop::collection::vec(line(), 1..=3);
            let lines = (start, other, lines).prop_map(|(start, other, mut lines)| {
                lines.extend(start.into_iter().chain(other).map(String::from));
                lines
            });
            (
                lines.prop_shuffle(),
                super::super::gaps(),
                super::super::folds(),
            )
        },
        |(lines, gap, fold)| {
            let of = model::Policy { gap, fold };
            let text = lines.join("\n");
            // The model takes one zone, which is UTC for a fragment in UTC.
            let utc = lines.iter().any(|line| line == "DTSTART:20240603T160000Z");
            let ours = modelled(&text, if utc { "UTC" } else { NEW_YORK }, of).map(|_| ());
            let got = compile(&text, NEW_YORK, of).map(|_| ());
            if waits(&text, &ours, &got.clone().map_err(fault)) {
                return tally.add(WAITING, 1);
            }
            assert_eq!(
                got.clone().map_err(fault),
                ours,
                "evaluator, then model: {text:?}, {got:?}"
            );
            tally.add(
                match ours {
                    Ok(()) => "read by both",
                    Err(Fault::Invalid) => "Invalid",
                    Err(Fault::MixedTimeBases) => "MixedTimeBases",
                    Err(Fault::Parameter) => "Parameter",
                    Err(Fault::ValueType) => "ValueType",
                    Err(Fault::LeapSecond) => "LeapSecond",
                    Err(Fault::OutOfRange) => "OutOfRange",
                    Err(Fault::Unsynchronized) => "Unsynchronized",
                    Err(Fault::MissingTime) => "MissingTime",
                    Err(Fault::RepeatedTime) => "RepeatedTime",
                    Err(other) => panic!("{other:?}: {text:?}"),
                },
                1,
            );
            let Err(Error::Invalid(reason)) = got else {
                return;
            };
            // Refused by both, and by the evaluator for the zero length.
            if reason == Reason::ZeroLength && ours == Err(Fault::Invalid) {
                let zero = |line: &String| line == "DURATION:PT0S";
                if lines.iter().any(zero) {
                    return tally.add("refused for a zero length: waits for step 2 of #241", 1);
                }
            }
            // The line of the fault, if it is one of a line: behind it, an unsupported
            // line is not reached.
            let marked = |lines: &[String]| {
                let text = format!("{}\nDURATION;X-A=1:PT1H", lines.join("\n"));
                model::read(&text).map(|_| ()) != Err(Fault::Parameter)
            };
            let line = (1..=lines.len()).find(|&n| marked(&lines[..n]));
            let line = line.map(|n| &lines[n - 1]);
            let listed = |line: &&String| line.starts_with("RDATE") || line.starts_with("EXDATE");
            let dated = line.filter(listed);
            if let Some(want) = dated.and_then(|line| named(line)) {
                assert_eq!(reason, want, "{text:?}");
                tally.add("Invalid with a named reason", 1);
            }
        },
    );
    tally.check(&[
        ("Invalid", 6_148),
        ("Invalid with a named reason", 2_419),
        ("LeapSecond", 874),
        ("MissingTime", 233),
        ("MixedTimeBases", 6_613),
        ("OutOfRange", 360),
        ("Parameter", 420),
        ("RepeatedTime", 225),
        ("Unsynchronized", 152),
        ("ValueType", 456),
        ("read by both", 3_889),
        ("refused for a zero length: waits for step 2 of #241", 92),
        (WAITING, 630),
    ]);
}
