//! Single-threaded release benchmark. Run allocation counting separately
//! so the timing binary can use the default allocator.
mod native;
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::ical::Stream;
use occura::recurrence::temporal::{Calendar, CronString, Field, Interval, Range, Spec};
use occura::recurrence::{
    Error, IanaZone, Instant, Length, Limits, Next, Occurrences, RecurrenceSet, Schedule, Series,
    Spans, Zone, PRE_TRANSITION,
};
use std::hint::black_box;
#[cfg(not(feature = "allocation-counts"))]
use std::time::Instant as Clock;

#[cfg(feature = "allocation-counts")]
mod memory {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static ALLOCS: AtomicUsize = AtomicUsize::new(0);
    static BYTES: AtomicUsize = AtomicUsize::new(0);
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    struct Meter;
    #[global_allocator]
    static METER: Meter = Meter;

    // SAFETY: forward unchanged pointers and layouts to System. Accounting
    // uses only allocation-free atomics. Default realloc uses alloc + copy.
    unsafe impl GlobalAlloc for Meter {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            if !ptr.is_null() {
                ALLOCS.fetch_add(1, Relaxed);
                BYTES.fetch_add(layout.size(), Relaxed);
                LIVE.fetch_add(layout.size(), Relaxed);
            }
            ptr
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size(), Relaxed);
            unsafe { System.dealloc(ptr, layout) };
        }
    }
    pub fn snapshot() -> (usize, usize, usize) {
        (
            ALLOCS.load(Relaxed),
            BYTES.load(Relaxed),
            LIVE.load(Relaxed),
        )
    }
}

fn bench<T>(name: &str, f: impl Fn() -> T) {
    black_box(f());
    #[cfg(feature = "allocation-counts")]
    {
        let (a, b, l) = memory::snapshot();
        let value = black_box(f());
        let (end, bytes, live) = memory::snapshot();
        if name == "compile_daily" {
            // A plan owns its schedule, so it is all the state a query needs.
            let state = std::mem::size_of_val(&value) + live - l;
            assert!(state < 512, "simple plan uses {state} bytes");
        }
        if matches!(
            name,
            "next_ny_hourly"
                | "count_60y"
                | "count_ny_daily"
                | "count_ny_secondly"
                | "count_1y"
                | "next_ny_minutely"
                | "next_ny_secondly"
                | "next_ny_daily"
                | "next_ny_spring"
                | "next_daily"
                | "matches_daily"
                | "preview_gap"
                | "preview_fold"
                | "preview_unique"
                | "resolve_fold"
                | "abi_one"
                | "abi_batch_16"
                | "direct_16"
                | "direct_one"
                | "next_ny_minutely_spring"
                | "cron_next_utc_minutely"
                | "cron_next_ny_daily"
                | "cron_next_ny_minutely_spring"
                | "cron_next_quartz_lw"
                | "cron_next_sparse_feb29"
                | "cron_previous_utc_minutely"
                | "cron_previous_ny_daily"
                | "cron_previous_ny_minutely_spring"
                | "cron_previous_quartz_lw"
                | "cron_previous_sparse_feb29"
                | "set_next_excluded"
                | "temporal_next_utc_minutely"
                | "temporal_next_ny_daily"
                | "temporal_next_ny_spring"
                | "temporal_next_interval"
                | "temporal_next_union"
                | "temporal_next_excluded"
                | "temporal_next_sparse_feb29"
                | "temporal_matches_ny"
                | "temporal_cron_next_utc_minutely"
                | "temporal_cron_next_ny_daily"
                | "temporal_cron_next_friday_13"
                | "temporal_cron_next_every"
                | "temporal_cron_next_mixed"
                | "temporal_cron_matches_ny"
                | "spans_end_of_daily"
                | "spans_end_of_ny"
                | "ical_next"
                | "series_next_plain"
        ) {
            assert_eq!(end - a, 0, "{name} allocated");
        }
        println!(
            "{name},{},{},{},{}",
            end - a,
            bytes - b,
            live - l,
            std::mem::size_of_val(&value)
        );
        drop(value);
    }
    #[cfg(not(feature = "allocation-counts"))]
    {
        let mut samples = Vec::with_capacity(2001);
        for _ in 0..2001 {
            let start = Clock::now();
            let result = black_box(f());
            samples.push(start.elapsed().as_nanos());
            drop(result);
        }
        samples.sort_unstable();
        println!(
            "{name},{},{},{},{}",
            samples[1000], samples[1900], samples[1980], samples[2000]
        );
    }
}

fn tick(text: &str) -> Instant {
    text.parse().unwrap()
}

fn main() {
    if cfg!(feature = "allocation-counts") {
        println!("case,allocations,allocated_bytes,retained_heap_bytes,inline_bytes");
    } else {
        println!("case,p50_ns,p95_ns,p99_ns,max_ns");
    }
    let source = "DTSTART:19900101T090000Z\nRRULE:FREQ=DAILY";
    let after = tick("20500101T090000Z");
    let expected = tick("20500102T090000Z");
    let daily = Schedule::parse(source).unwrap();
    let plan = daily.compile().unwrap();
    let next = || black_box(&plan).next(black_box(after), 1);
    assert_eq!(next(), Ok(Next::At(expected)));
    bench("clock", || black_box(0usize));
    bench("parse_daily", || {
        Schedule::parse(black_box(source)).unwrap()
    });
    bench("compile_daily", || black_box(&daily).compile().unwrap());
    bench("next_daily", next);
    assert_eq!(plan.matches(expected, 1), Ok(true));
    bench("matches_daily", || {
        black_box(&plan).matches(black_box(expected), 1)
    });
    let window = after..tick("20500201T090000Z");
    let limits = Limits { items: 8, work: 9 };
    let page = || {
        black_box(&plan)
            .between(black_box(window.clone()), limits)
            .unwrap()
    };
    let cursor = page().more.unwrap();
    let resume = || {
        black_box(&plan)
            .resume(black_box(window.clone()), cursor, limits)
            .unwrap()
    };
    assert_eq!(resume().items[0], tick("20500109T090000Z"));
    bench("between_8", page);
    bench("resume_8", resume);

    let zone = IanaZone::load("America/New_York").unwrap();
    let request = native::Request {
        after: after.unix_seconds(),
        work: 4,
    };
    let requests = core::array::from_fn(|i| native::Request {
        after: request.after + i as i64,
        ..request
    });
    let direct = |q: native::Request| {
        plan.next(Instant::from_unix(q.after).unwrap(), q.work as usize)
            .unwrap()
    };
    let batch = native::call_batch(&plan, requests);
    for (q, reply) in requests.into_iter().zip(batch) {
        assert_eq!(native::call(&plan, q), reply);
        assert_eq!(reply.code, 0);
        assert_eq!(
            direct(q),
            Next::At(Instant::from_unix(reply.seconds).unwrap())
        );
    }
    bench("direct_one", || direct(black_box(request)));
    bench("abi_one", || {
        native::call(black_box(&plan), black_box(request))
    });
    bench("direct_16", || black_box(requests).map(direct));
    bench("abi_batch_16", || {
        native::call_batch(black_box(&plan), black_box(requests))
    });
    for (name, label) in [
        ("preview_gap", "20240310T023000"),
        ("preview_fold", "20241103T013000"),
        ("preview_unique", "20240311T023000"),
    ] {
        let local = label.parse().unwrap();
        bench(name, || zone.as_zone().preview(black_box(local)).unwrap());
    }
    let fold = zone
        .as_zone()
        .preview("20241103T013000".parse().unwrap())
        .unwrap();
    bench("resolve_fold", || {
        black_box(&fold)
            .resolve(occura::recurrence::LITERAL_CLOCK)
            .unwrap()
    });
    let dense =
        Schedule::parse("DTSTART;TZID=America/New_York:19900101T090000\nRRULE:FREQ=MINUTELY")
            .unwrap();
    let minutes = dense.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
    let before = tick("20240310T065959Z");
    let transition = || black_box(&minutes).next(black_box(before), 3000);
    assert_eq!(transition(), Ok(Next::At(tick("20240310T070000Z"))));
    bench("next_ny_minutely_spring", transition);
    let local =
        Schedule::parse("DTSTART;TZID=America/New_York:19900101T090000\nRRULE:FREQ=DAILY").unwrap();
    let zoned = local.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
    let spring = tick("20240309T140000Z");
    let dst = || black_box(&zoned).next(black_box(spring), 4);
    assert_eq!(dst(), Ok(Next::At(tick("20240310T130000Z"))));
    bench("next_ny_spring", dst);
    let ordinary = || black_box(&zoned).next(black_box(after), 4);
    assert_eq!(ordinary(), Ok(Next::At(tick("20500101T140000Z"))));
    bench("next_ny_daily", ordinary);

    for (freq, name, expected) in [
        ("HOURLY", "next_ny_hourly", "20500101T100000Z"),
        ("MINUTELY", "next_ny_minutely", "20500101T090100Z"),
        ("SECONDLY", "next_ny_secondly", "20500101T090001Z"),
    ] {
        let source = format!("DTSTART;TZID=America/New_York:19900101T090000\nRRULE:FREQ={freq}");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
        let call = || black_box(&plan).next(black_box(after), 200000);
        assert_eq!(call(), Ok(Next::At(tick(expected))));
        bench(name, call);
    }

    for (freq, name, expected) in [
        ("DAILY", "count_ny_daily", "20500101T140000Z"),
        ("SECONDLY", "count_ny_secondly", "20500101T090001Z"),
    ] {
        let source = format!(
            "DTSTART;TZID=America/New_York:19900101T090000\nRRULE:FREQ={freq};COUNT=2000000000"
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
        let call = || black_box(&plan).next(black_box(after), 2_000_000_000);
        assert_eq!(call(), Ok(Next::At(tick(expected))));
        bench(name, call);
    }

    // Filtered and counted minutely rules around the spring change of 2024.
    // Their scans are bounded by the offsets of the zone.
    for (name, start, rule, from, to, hits) in [
        (
            "ny_minutely_hour_next_spring",
            "20240301T020000",
            "FREQ=MINUTELY;BYHOUR=2",
            "20240309T080000Z",
            "20240312T000000Z",
            1,
        ),
        (
            "ny_minutely_hour_week_spring",
            "20240301T090000",
            "FREQ=MINUTELY;BYHOUR=9;BYMINUTE=0",
            "20240307T000000Z",
            "20240314T000000Z",
            7,
        ),
        (
            "ny_minutely_counted_next_spring",
            "20240301T090000",
            "FREQ=MINUTELY;BYHOUR=9;COUNT=100000",
            "20240309T150000Z",
            "20240312T000000Z",
            1,
        ),
        (
            "ny_minutely_counted_week_spring",
            "20240301T090000",
            "FREQ=MINUTELY;BYHOUR=9;BYMINUTE=0;COUNT=1000",
            "20240307T000000Z",
            "20240314T000000Z",
            7,
        ),
    ] {
        let source = format!("DTSTART;TZID=America/New_York:{start}\nRRULE:{rule}");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
        let window = tick(from)..tick(to);
        let limits = Limits {
            work: 100_000,
            items: if hits == 1 { 1 } else { 16 },
        };
        let call = || black_box(&plan).between(window.clone(), limits).unwrap();
        assert_eq!(call().items.len(), hits, "{name}");
        bench(name, call);
    }

    let monthly = Schedule::parse(
        "DTSTART:19900131T090000Z\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
    )
    .unwrap();
    let last = monthly.compile().unwrap();
    let complex = || black_box(&last).next(black_box(after), 4);
    assert_eq!(complex(), Ok(Next::At(tick("20500131T090000Z"))));
    bench("next_last_weekday", complex);

    let counted = Schedule::parse(
        "DTSTART:19900101T090000Z\nRRULE:FREQ=DAILY;COUNT=30000;BYDAY=MO,TU,WE,TH,FR",
    )
    .unwrap();
    let weekdays = counted.compile().unwrap();
    for (name, start, answer) in [
        ("count_1y", "19910101T090000Z", "19910102T090000Z"),
        ("count_60y", "20500101T090000Z", "20500103T090000Z"),
    ] {
        let at = tick(start);
        let call = || black_box(&weekdays).next(black_box(at), 30000);
        assert_eq!(call(), Ok(Next::At(tick(answer))));
        bench(name, call);
    }
    // Counted shapes outside the point shortcuts. Each one consumes sixty
    // years of COUNT before the window. Budgets cover the logical prefix.
    let ny = "DTSTART;TZID=America/New_York:19900101T090000\nRRULE:";
    let utc = "DTSTART:19900101T090000Z\nRRULE:";
    let exdate = "\nEXDATE;TZID=America/New_York:19950704T090000";
    let work = 100_000_000;
    let week = after..tick("20500110T140000Z");
    for (name, source, zoned, first, hits) in [
        (
            "count_ny_daily_exdate",
            format!("{ny}FREQ=DAILY;COUNT=30000{exdate}"),
            true,
            "20500101T140000Z",
            8,
        ),
        (
            "count_ny_weekly",
            format!("{ny}FREQ=WEEKLY;COUNT=5000"),
            true,
            "20500103T140000Z",
            1,
        ),
        (
            "count_ny_workdays",
            format!("{ny}FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=20000"),
            true,
            "20500103T140000Z",
            5,
        ),
        (
            "count_ny_minutely_exdate",
            format!("{ny}FREQ=MINUTELY;COUNT=40000000{exdate}"),
            true,
            "20500101T090100Z",
            8,
        ),
        (
            "count_workdays",
            format!("{utc}FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=20000"),
            false,
            "20500103T090000Z",
            6,
        ),
        (
            "count_monthly",
            format!("{utc}FREQ=MONTHLY;COUNT=5000"),
            false,
            "20500201T090000Z",
            1,
        ),
        (
            "count_first_monday",
            format!("{utc}FREQ=MONTHLY;BYDAY=1MO;COUNT=5000"),
            false,
            "20500103T090000Z",
            1,
        ),
    ] {
        let schedule = Schedule::parse(&source).unwrap();
        let plan = if zoned {
            schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap()
        } else {
            schedule.compile().unwrap()
        };
        let call = || black_box(&plan).next(black_box(after), work);
        assert_eq!(call(), Ok(Next::At(tick(first))), "{name}");
        bench(&format!("{name}_next"), call);
        let limits = Limits { items: 8, work };
        let page = || black_box(&plan).between(black_box(week.clone()), limits);
        assert_eq!(page().unwrap().items.len(), hits, "{name}");
        bench(&format!("{name}_between"), page);
    }

    windows(&zone);

    let sparse =
        Schedule::parse("DTSTART:19900101T090000Z\nRRULE:FREQ=SECONDLY;BYMONTH=1").unwrap();
    let sparse = sparse.compile().unwrap();
    let feb = tick("20500201T090000Z");
    let reject = || black_box(&sparse).next(black_box(feb), 128);
    assert_eq!(reject(), Err(Error::BudgetExceeded));
    bench("sparse_budget_128", reject);

    let vixie = "*/15 9-17 * * mon-fri";
    bench("cron_parse_vixie", || {
        Cron::parse(Dialect::Vixie, black_box(vixie)).unwrap()
    });
    let crons: [(&str, Dialect, &str, bool, &str, &str); 5] = [
        (
            "cron_next_utc_minutely",
            Dialect::Vixie,
            "* * * * *",
            false,
            "20500101T090000Z",
            "20500101T090100Z",
        ),
        (
            "cron_next_ny_daily",
            Dialect::Vixie,
            "30 9 * * *",
            true,
            "20500101T090000Z",
            "20500101T143000Z",
        ),
        // 13 March 2050: 02:00 EST becomes 03:00 EDT.
        (
            "cron_next_ny_minutely_spring",
            Dialect::Kubernetes,
            "* * * * *",
            true,
            "20500313T065900Z",
            "20500313T070000Z",
        ),
        // 31 January 2050 is a Monday.
        (
            "cron_next_quartz_lw",
            Dialect::Quartz,
            "0 0 12 LW * ?",
            false,
            "20500101T090000Z",
            "20500131T120000Z",
        ),
        // 2100 is not a leap year.
        (
            "cron_next_sparse_feb29",
            Dialect::Kubernetes,
            "0 0 29 2 *",
            false,
            "20970101T000000Z",
            "21040229T000000Z",
        ),
    ];
    for (name, dialect, text, zoned, start, answer) in crons {
        let cron = Cron::parse(dialect, text).unwrap();
        let plan = if zoned {
            cron.compile_in(zone.as_zone(), None).unwrap()
        } else {
            cron.compile().unwrap()
        };
        let at = tick(start);
        let call = || black_box(&plan).next(black_box(at), 100_000);
        assert_eq!(call(), Ok(Next::At(tick(answer))));
        bench(name, call);
    }
    previous(&zone);
    let days = Schedule::parse("DTSTART:19900101T090000Z\nRRULE:FREQ=DAILY").unwrap();
    let days = days.compile().unwrap();
    let firsts = Cron::parse(Dialect::Kubernetes, "0 9 1 * *").unwrap();
    let firsts = firsts.compile().unwrap();
    // What a set that keeps its two plans takes, inline and on the heap.
    bench("set_build", || {
        RecurrenceSet::new()
            .include(days.clone())
            .exclude(firsts.clone())
    });
    let set = RecurrenceSet::new().include(days).exclude(firsts);
    let eve = tick("20491231T090000Z");
    let excluded = || black_box(&set).next(black_box(eve), 1000);
    assert_eq!(excluded(), Ok(Next::At(tick("20500102T090000Z"))));
    bench("set_next_excluded", excluded);

    temporal(&zone);
    spans(&zone);
    calendar_files(&zone);
    series(&zone);
}

/// The overlap query, and the end of one occurrence. A page is allocated, as
/// is the list of starts that wait for their end. `end_of` is asserted to be
/// allocation-free.
fn spans(zone: &IanaZone) {
    let pairs = |page: &Spans| -> Vec<(Instant, Instant)> {
        page.items().iter().map(|i| (i.start(), i.end())).collect()
    };
    let expected = |items: &[(&str, &str)]| -> Vec<(Instant, Instant)> {
        items.iter().map(|&(s, e)| (tick(s), tick(e))).collect()
    };
    let limits = |items| Limits { items, work: 1_000 };
    let new_york = |text: &str| {
        let schedule = Schedule::parse(text).unwrap();
        schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap()
    };
    let utc = |text: &str| Schedule::parse(text).unwrap().compile().unwrap();

    let hour = utc("DTSTART:19900101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY");
    let start = tick("20500101T090000Z");
    let end = || black_box(&hour).end_of(black_box(start), 100);
    assert_eq!(end(), Ok(Some(tick("20500101T100000Z"))));
    bench("spans_end_of_daily", end);
    // 09:00 EST to 09:00 EST on the next day.
    let day =
        new_york("DTSTART;TZID=America/New_York:19900101T090000\nDURATION:P1D\nRRULE:FREQ=DAILY");
    let start = tick("20500101T140000Z");
    let end = || black_box(&day).end_of(black_box(start), 100);
    assert_eq!(end(), Ok(Some(tick("20500102T140000Z"))));
    bench("spans_end_of_ny", end);

    // Two examples of the contract. Of the hourly starts, 08:00 ended at 11:30.
    let hourly = utc("DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY");
    let window = tick("20240102T120000Z")..tick("20240102T130000Z");
    let page = || {
        black_box(&hourly)
            .overlapping(black_box(window.clone()), limits(8))
            .unwrap()
    };
    let items = expected(&[
        ("20240102T090000Z", "20240102T123000Z"),
        ("20240102T100000Z", "20240102T133000Z"),
        ("20240102T110000Z", "20240102T143000Z"),
        ("20240102T120000Z", "20240102T153000Z"),
    ]);
    assert_eq!(pairs(&page()), items);
    assert_eq!(page().more(), None);
    bench("spans_overlapping_hourly", page);
    let last = tick("20240102T100000Z");
    let resume = || {
        black_box(&hourly)
            .resume_overlapping(black_box(window.clone()), (last, last), limits(2))
            .unwrap()
    };
    assert_eq!(pairs(&resume()), items[2..]);
    bench("spans_resume_hourly", resume);
    let overnight =
        new_york("DTSTART;TZID=America/New_York:20240308T220000\nDURATION:PT10H\nRRULE:FREQ=DAILY");
    let window = tick("20240310T120000Z")..tick("20240310T123000Z");
    let page = || {
        black_box(&overnight)
            .overlapping(black_box(window.clone()), limits(8))
            .unwrap()
    };
    let items = expected(&[("20240310T030000Z", "20240310T130000Z")]);
    assert_eq!(pairs(&page()), items);
    bench("spans_overlapping_ny_overnight", page);

    // A nominal day on every minute. The search begins V = 1 hour before the
    // least start in progress, so r = 60 ends are computed and rejected.
    let minutely = new_york(
        "DTSTART;TZID=America/New_York:19900101T090000\nDURATION:P1D\nRRULE:FREQ=MINUTELY",
    );
    let window = tick("20500101T090000Z")..tick("20500102T090000Z");
    let page = || {
        black_box(&minutely)
            .overlapping(black_box(window.clone()), limits(2))
            .unwrap()
    };
    let items = expected(&[
        ("20491231T090100Z", "20500101T090100Z"),
        ("20491231T090200Z", "20500101T090200Z"),
    ]);
    assert_eq!(pairs(&page()), items);
    assert!(page().more().is_some());
    bench("spans_overlapping_ny_minutely", page);

    // A length of the sixty years from 1990 to 2050, which are 21,915 days.
    // The occurrence of 1 January 1990 ends where the window begins.
    let long = utc("DTSTART:19900101T090000Z\nRRULE:FREQ=DAILY")
        .lasting(Length::exact(21_915 * 86_400))
        .unwrap();
    let page = || {
        black_box(&long)
            .overlapping(black_box(window.clone()), limits(2))
            .unwrap()
    };
    let items = expected(&[
        ("19900102T090000Z", "20500102T090000Z"),
        ("19900103T090000Z", "20500103T090000Z"),
    ]);
    assert_eq!(pairs(&page()), items);
    bench("spans_overlapping_sixty_years", page);

    // A day from 09:30 and from 09:00 EST, through the other two formats.
    let cron = Cron::parse(Dialect::Vixie, "30 9 * * *").unwrap();
    let cron = cron.compile_in(zone.as_zone(), None).unwrap();
    let cron = cron.lasting(Length::nominal(1, 0)).unwrap();
    let page = || {
        black_box(&cron)
            .overlapping(black_box(window.clone()), limits(8))
            .unwrap()
    };
    let items = expected(&[
        ("20491231T143000Z", "20500101T143000Z"),
        ("20500101T143000Z", "20500102T143000Z"),
    ]);
    assert_eq!(pairs(&page()), items);
    bench("spans_overlapping_cron_ny", page);
    let nine = Calendar::daily()
        .with(Field::Hour, &[Range::value(9)])
        .unwrap();
    let spec = Spec::new().calendar(nine).unwrap();
    let spec = spec.compile_in(zone.as_zone(), None).unwrap();
    let spec = spec.lasting(Length::nominal(1, 0)).unwrap();
    let page = || {
        black_box(&spec)
            .overlapping(black_box(window.clone()), limits(8))
            .unwrap()
    };
    let items = expected(&[
        ("20491231T140000Z", "20500101T140000Z"),
        ("20500101T140000Z", "20500102T140000Z"),
    ]);
    assert_eq!(pairs(&page()), items);
    bench("spans_overlapping_temporal_ny", page);

    // The daily event of an hour, without the firsts of a month.
    let firsts = Cron::parse(Dialect::Kubernetes, "0 9 1 * *").unwrap();
    let set = RecurrenceSet::new()
        .include(hour)
        .exclude(firsts.compile().unwrap());
    let window = tick("20491231T093000Z")..tick("20500103T000000Z");
    let page = || {
        black_box(&set)
            .overlapping(black_box(window.clone()), limits(8))
            .unwrap()
    };
    let items = expected(&[
        ("20491231T090000Z", "20491231T100000Z"),
        ("20500102T090000Z", "20500102T100000Z"),
    ]);
    assert_eq!(pairs(&page()), items);
    bench("spans_overlapping_set", page);
}

/// A calendar file with two events, invented for these rows. The first is a
/// weekly meeting without one of its Mondays, the second a daily one whose
/// instance of 1 January 2050 is moved from 09:00 to 15:00.
const CALENDAR: &[u8] = b"BEGIN:VCALENDAR\r\n\
    VERSION:2.0\r\n\
    PRODID:-//Example//EN\r\n\
    BEGIN:VEVENT\r\n\
    UID:weekly@example.com\r\n\
    DTSTAMP:19900101T000000Z\r\n\
    DTSTART;TZID=America/New_York:19900101T090000\r\n\
    DURATION:PT1H\r\n\
    SUMMARY:Weekly\r\n\
    RRULE:FREQ=WEEKLY\r\n\
    EXDATE;TZID=America/New_York:20500103T090000\r\n\
    END:VEVENT\r\n\
    BEGIN:VEVENT\r\n\
    UID:daily@example.com\r\n\
    DTSTAMP:19900101T000000Z\r\n\
    DTSTART;TZID=America/New_York:19900101T090000\r\n\
    DURATION:PT1H\r\n\
    SUMMARY:Daily\r\n\
    RRULE:FREQ=DAILY\r\n\
    END:VEVENT\r\n\
    BEGIN:VEVENT\r\n\
    UID:daily@example.com\r\n\
    DTSTAMP:19900101T000000Z\r\n\
    RECURRENCE-ID;TZID=America/New_York:20500101T090000\r\n\
    DTSTART;TZID=America/New_York:20500101T150000\r\n\
    DURATION:PT1H\r\n\
    SUMMARY:Moved\r\n\
    END:VEVENT\r\n\
    END:VCALENDAR\r\n";

/// Reading a file, compiling its events and asking a series. Loading the zone
/// is outside every row. Reading and compiling allocate. So does a query of a
/// series with an override, which collects its answer, and a query of a series
/// without one is asserted to be free.
fn calendar_files(zone: &IanaZone) {
    let read = || Stream::read(black_box(CALENDAR)).unwrap();
    let stream = read();
    assert_eq!(stream.events().len(), 2);
    bench("ical_read", read);
    let zones = |_: &str| -> Result<Zone, Error> { Ok(zone.as_zone()) };
    let after = tick("20500101T090000Z");
    // 1 January 2050 is a Saturday. Monday the 3rd is excluded, so the weekly
    // meeting is next on the 10th, at 09:00 EST. The daily one is that day at
    // 15:00 EST.
    for (row, query, event, answer) in [
        ("ical_compile", "ical_next", 0, "20500110T140000Z"),
        (
            "ical_compile_override",
            "ical_next_override",
            1,
            "20500101T200000Z",
        ),
    ] {
        let event = stream.events().nth(event).unwrap();
        let compile = || {
            black_box(&event)
                .compile(black_box(&zones), None, PRE_TRANSITION)
                .unwrap()
        };
        let series = compile();
        let next = || black_box(&series).next(black_box(after), 100);
        assert_eq!(next(), Ok(Next::At(tick(answer))), "{query}");
        bench(row, compile);
        bench(query, next);
    }
}

/// A daily event of an hour at 09:00 in New York with overrides, and the most
/// overrides that a series can have. January is at -05:00.
fn series(zone: &IanaZone) {
    let compile = |text: &str| {
        let schedule = Schedule::parse(text).unwrap();
        schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap()
    };
    let daily =
        compile("DTSTART;TZID=America/New_York:19900101T090000\nDURATION:PT1H\nRRULE:FREQ=DAILY");
    // January 3 is at 15:00, and January 4 is cancelled.
    let changes = [
        "RECURRENCE-ID;TZID=America/New_York:20500103T090000\n\
         DTSTART;TZID=America/New_York:20500103T150000\nDURATION:PT1H",
        "RECURRENCE-ID;TZID=America/New_York:20500104T090000\nSTATUS:CANCELLED",
    ];
    // From December 2049 on it is at 10:30 for half an hour.
    let later = "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20491201T090000\n\
                 DTSTART;TZID=America/New_York:20491201T103000\nDURATION:PT30M";
    let build = |overrides: &[&str]| {
        let builder = Series::builder(daily.clone());
        let add =
            |builder: occura::recurrence::SeriesBuilder, text: &&str| builder.with_override(text);
        overrides.iter().fold(builder, add).build().unwrap()
    };
    let plain = build(&[]);
    let moved = build(&changes);
    let ranged = build(&[later, changes[0], changes[1]]);
    bench("series_build", || build(black_box(&changes)));

    let after = tick("20500102T150000Z");
    for (name, series, expected) in [
        ("series_next_plain", &plain, "20500103T140000Z"),
        ("series_next_moved", &moved, "20500103T200000Z"),
        ("series_next_range", &ranged, "20500102T153000Z"),
    ] {
        let next = || black_box(series).next(black_box(after), 100);
        assert_eq!(next(), Ok(Next::At(tick(expected))));
        bench(name, next);
    }
    let gone = tick("20500103T140000Z");
    let matches = || black_box(&moved).matches(black_box(gone), 100);
    assert_eq!(matches(), Ok(false));
    bench("series_matches_moved", matches);

    let window = tick("20500102T143000Z")..tick("20500106T000000Z");
    let limits = Limits {
        items: 8,
        work: 100,
    };
    for (name, series, expected) in [
        (
            "series_overlapping_moved",
            &moved,
            [
                ("20500102T140000Z", "20500102T150000Z"),
                ("20500103T200000Z", "20500103T210000Z"),
                ("20500105T140000Z", "20500105T150000Z"),
            ],
        ),
        (
            "series_overlapping_range",
            &ranged,
            [
                ("20500102T153000Z", "20500102T160000Z"),
                ("20500103T200000Z", "20500103T210000Z"),
                ("20500105T153000Z", "20500105T160000Z"),
            ],
        ),
    ] {
        let page = || {
            black_box(series)
                .overlapping(black_box(window.clone()), limits)
                .unwrap()
        };
        let items = page();
        let items = items.items().iter().map(|item| (item.start(), item.end()));
        let expected = expected.map(|(start, end)| (tick(start), tick(end)));
        assert_eq!(items.collect::<Vec<_>>(), expected);
        bench(name, page);
    }

    // Every second day is an hour later, 65,536 times to the year 2348. January 3 of
    // 2050 is day 21,917, an odd one, so only a range moves it.
    let hour = Schedule::parse("DTSTART:19900101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY");
    let hour = hour.unwrap().compile().unwrap();
    let first = tick("19900101T090000Z").unix_seconds();
    for (name, range, expected) in [
        ("series_next_65536", "", "20500103T090000Z"),
        (
            "series_next_65536_ranges",
            ";RANGE=THISANDFUTURE",
            "20500103T100000Z",
        ),
    ] {
        let mut builder = Series::builder(hour.clone());
        for i in 0..65_536 {
            let key = first + 2 * i * 86_400;
            let [key, start] = [key, key + 3_600].map(|t| Instant::from_unix(t).unwrap());
            let text = format!("RECURRENCE-ID{range}:{key}\nDTSTART:{start}\nDURATION:PT1H");
            builder = builder.with_override(&text);
        }
        let series = builder.build().unwrap();
        let next = || black_box(&series).next(black_box(after), 70_000);
        assert_eq!(next(), Ok(Next::At(tick(expected))));
        bench(name, next);
    }
}

/// Queries of sub-daily rules in a zone that the shortcuts of `next` for
/// plain rules do not reach. The windows are a day long and ask for two items,
/// like `due` in the batch benchmark.
fn windows(zone: &IanaZone) {
    let compile = |rule: &str| {
        let source = format!("DTSTART;TZID=America/New_York:19900101T090000\nRRULE:{rule}");
        let schedule = Schedule::parse(&source).unwrap();
        schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap()
    };
    let limits = Limits {
        items: 2,
        work: 100_000,
    };
    let minutely = compile("FREQ=MINUTELY");
    // 1 January 1990 is a Monday and 10 March 2024, the day of the change, a
    // Sunday. Both days are in the rule.
    let weekend = compile("FREQ=MINUTELY;BYDAY=SA,SU,MO");
    let hourly = compile("FREQ=HOURLY");
    // In the spring rows label 01:59 is 06:59 UTC. Label 02:00 does not exist
    // and takes the offset before the change, so it is 07:00 UTC.
    for (name, plan, start, end, items) in [
        (
            "between_ny_minutely",
            &minutely,
            "20500101T090000Z",
            "20500102T090000Z",
            ["20500101T090000Z", "20500101T090100Z"],
        ),
        (
            "between_ny_minutely_spring",
            &minutely,
            "20240310T065900Z",
            "20240311T065900Z",
            ["20240310T065900Z", "20240310T070000Z"],
        ),
        (
            "between_ny_minutely_byday",
            &weekend,
            "20500101T090000Z",
            "20500102T090000Z",
            ["20500101T090000Z", "20500101T090100Z"],
        ),
        (
            "between_ny_hourly",
            &hourly,
            "20500101T090000Z",
            "20500102T090000Z",
            ["20500101T090000Z", "20500101T100000Z"],
        ),
    ] {
        let window = tick(start)..tick(end);
        let page = || black_box(plan).between(black_box(window.clone()), limits);
        let found = page().unwrap();
        assert_eq!(found.items, items.map(tick), "{name}");
        assert_eq!(found.more, Some(tick(items[1])), "{name}");
        bench(name, page);
    }
    let window = tick("20500101T090000Z")..tick("20500102T090000Z");
    let last = tick("20500101T090100Z");
    let resume = || black_box(&minutely).resume(black_box(window.clone()), last, limits);
    assert_eq!(
        resume().unwrap().items,
        ["20500101T090200Z", "20500101T090300Z"].map(tick)
    );
    bench("resume_ny_minutely", resume);
    let matches = || black_box(&minutely).matches(black_box(last), limits.work);
    assert_eq!(matches(), Ok(true));
    bench("matches_ny_minutely", matches);

    // The last row starts on Tuesday 4 January 2050. The next Monday starts
    // at 05:00 UTC, and every minute until then is tested.
    let mondays = compile("FREQ=MINUTELY;BYDAY=MO");
    for (name, plan, after, answer) in [
        (
            "next_ny_minutely_byday",
            &weekend,
            "20500101T090000Z",
            "20500101T090100Z",
        ),
        (
            "next_ny_minutely_byday_spring",
            &weekend,
            "20240310T060000Z",
            "20240310T060100Z",
        ),
        (
            "next_ny_minutely_byday_far",
            &mondays,
            "20500104T090000Z",
            "20500110T050000Z",
        ),
    ] {
        let next = || black_box(plan).next(black_box(tick(after)), limits.work);
        assert_eq!(next(), Ok(Next::At(tick(answer))), "{name}");
        bench(name, next);
    }
}

/// The expressions of the `cron_next_` rows, searched backward.
fn previous(zone: &IanaZone) {
    let rows: [(&str, Dialect, &str, bool, &str, &str); 5] = [
        (
            "cron_previous_utc_minutely",
            Dialect::Vixie,
            "* * * * *",
            false,
            "20500101T090000Z",
            "20500101T085900Z",
        ),
        (
            "cron_previous_ny_daily",
            Dialect::Vixie,
            "30 9 * * *",
            true,
            "20500101T090000Z",
            "20491231T143000Z",
        ),
        // 03:00 EDT follows 01:59 EST on 13 March 2050.
        (
            "cron_previous_ny_minutely_spring",
            Dialect::Kubernetes,
            "* * * * *",
            true,
            "20500313T070000Z",
            "20500313T065900Z",
        ),
        // 31 December 2049 is a Friday.
        (
            "cron_previous_quartz_lw",
            Dialect::Quartz,
            "0 0 12 LW * ?",
            false,
            "20500131T120000Z",
            "20491231T120000Z",
        ),
        // 2100 is not a leap year.
        (
            "cron_previous_sparse_feb29",
            Dialect::Kubernetes,
            "0 0 29 2 *",
            false,
            "21040229T000000Z",
            "20960229T000000Z",
        ),
    ];
    for (name, dialect, text, zoned, start, answer) in rows {
        let cron = Cron::parse(dialect, text).unwrap();
        let plan = if zoned {
            cron.compile_in(zone.as_zone(), None).unwrap()
        } else {
            cron.compile().unwrap()
        };
        let at = tick(start);
        let call = || black_box(&plan).previous(black_box(at), 100_000);
        assert_eq!(call(), Ok(Next::At(tick(answer))));
        bench(name, call);
    }
}

/// Temporal spec queries. `between` allocates its page, compiling copies the
/// fields and parsing a cron string copies its text. Every other row is
/// asserted to be allocation-free.
fn temporal(zone: &IanaZone) {
    let set = |c: Calendar, field, range| c.with(field, &[range]).unwrap();
    let at_hour = |h| set(Calendar::daily(), Field::Hour, Range::value(h));
    let spec = |c| Spec::new().calendar(c).unwrap();
    let every_hour = set(Calendar::daily(), Field::Hour, Range::span(0, 23));
    let minutely = spec(set(every_hour.clone(), Field::Minute, Range::span(0, 59)));
    let nine = spec(at_hour(9));
    let next = |name, spec: &Spec, zoned: bool, after: &str, answer: &str| {
        let plan = if zoned {
            spec.compile_in(zone.as_zone(), None).unwrap()
        } else {
            spec.compile().unwrap()
        };
        let after = tick(after);
        let call = || black_box(&plan).next(black_box(after), 100_000);
        assert_eq!(call(), Ok(Next::At(tick(answer))), "{name}");
        bench(name, call);
    };

    // Second 0 of every minute: the minute after 09:00:00.
    next(
        "temporal_next_utc_minutely",
        &minutely,
        false,
        "20500101T090000Z",
        "20500101T090100Z",
    );
    // The cursor is 04:00 EST on 1 January. 09:00 EST is 14:00 UTC.
    next(
        "temporal_next_ny_daily",
        &nine,
        true,
        "20500101T090000Z",
        "20500101T140000Z",
    );
    // The cursor is 01:59 EST on 9 March 2025. Labels 02:00 to 02:59 do not
    // exist, and the next one, 03:00 EDT, is 07:00 UTC.
    next(
        "temporal_next_ny_spring",
        &minutely,
        true,
        "20250309T065900Z",
        "20250309T070000Z",
    );
    // Unix seconds of 09:00 UTC divide by 3,600, so the member that is 900
    // seconds into the hour is 09:15.
    let hourly = Spec::new()
        .interval(Interval::new(3600, 900).unwrap())
        .unwrap();
    next(
        "temporal_next_interval",
        &hourly,
        false,
        "20500101T090000Z",
        "20500101T091500Z",
    );
    // New York 09:00 is 14:00 UTC and 17:00 is 22:00 UTC. The daily interval
    // is at 16:00 UTC. The least of the three is 14:00.
    let union = spec(at_hour(9))
        .calendar(at_hour(17))
        .unwrap()
        .interval(Interval::new(86400, 16 * 3600).unwrap())
        .unwrap();
    let day = tick("20500101T090000Z")..tick("20500102T090000Z");
    let members = union
        .compile_in(zone.as_zone(), None)
        .unwrap()
        .between(
            day,
            Limits {
                items: 8,
                work: 100,
            },
        )
        .unwrap();
    assert_eq!(
        members.items,
        ["20500101T140000Z", "20500101T160000Z", "20500101T220000Z"].map(tick)
    );
    next(
        "temporal_next_union",
        &union,
        true,
        "20500101T090000Z",
        "20500101T140000Z",
    );
    // 1 January 2050 is a Saturday. The first weekday, Monday the 3rd, is
    // excluded, so the answer is 09:00 EST on Tuesday the 4th.
    let third = set(at_hour(9), Field::DayOfMonth, Range::value(3));
    let third = set(third, Field::Month, Range::value(1));
    let weekdays = spec(set(at_hour(9), Field::DayOfWeek, Range::span(1, 5)))
        .exclude(third)
        .unwrap();
    next(
        "temporal_next_excluded",
        &weekdays,
        true,
        "20500101T090000Z",
        "20500104T140000Z",
    );
    // The first leap year after 2049 is 2052.
    let leap = set(Calendar::daily(), Field::DayOfMonth, Range::value(29));
    let leap = spec(set(leap, Field::Month, Range::value(2)));
    next(
        "temporal_next_sparse_feb29",
        &leap,
        false,
        "20490101T000000Z",
        "20520229T000000Z",
    );

    let plan = nine.compile_in(zone.as_zone(), None).unwrap();
    // 09:00 EST.
    let hit = tick("20500101T140000Z");
    let matches = || black_box(&plan).matches(black_box(hit), 100_000);
    assert_eq!(matches(), Ok(true));
    bench("temporal_matches_ny", matches);

    // The local day 1 January is [05:00, 05:00 next day) UTC and holds
    // 24 * 4 = 96 quarter hours, the last at 23:45 EST.
    let quarters = spec(set(every_hour, Field::Minute, Range::new(0, 59, 15)));
    let quarters = quarters.compile_in(zone.as_zone(), None).unwrap();
    let day = tick("20500101T050000Z")..tick("20500102T050000Z");
    let limits = Limits {
        items: 100,
        work: 1000,
    };
    let between = || black_box(&quarters).between(black_box(day.clone()), limits);
    let page = between().unwrap();
    assert_eq!(page.items.len(), 96);
    assert_eq!(page.items[0], day.start);
    assert_eq!(page.items[95], tick("20500102T044500Z"));
    assert_eq!(page.more, None);
    bench("temporal_between_ny_day", between);

    // Compiling copies the fields of each calendar. The answer check is
    // the daily 09:00 one above.
    let compile = || black_box(&nine).compile_in(black_box(zone.as_zone()), None);
    assert_eq!(
        compile().unwrap().next(tick("20500101T090000Z"), 100_000),
        Ok(Next::At(hit))
    );
    bench("temporal_compile", compile);

    // The same queries with cron strings as the members.
    let cron = |text| Spec::new().cron_string(CronString::parse(text).unwrap());
    let cron = |text| cron(text).unwrap();
    next(
        "temporal_cron_next_utc_minutely",
        &cron("* * * * *"),
        false,
        "20500101T090000Z",
        "20500101T090100Z",
    );
    // The prefix names the zone that the spec is compiled in.
    let nine = cron("CRON_TZ=America/New_York 0 9 * * *");
    assert_eq!(nine.zone_name(), Some("America/New_York"));
    next(
        "temporal_cron_next_ny_daily",
        &nine,
        true,
        "20500101T090000Z",
        "20500101T140000Z",
    );
    // Both day fields must match. 1 January 2050 is a Saturday, so the 13th
    // is a Thursday in January, a Sunday in February and March, a Wednesday
    // in April and a Friday in May.
    next(
        "temporal_cron_next_friday_13",
        &cron("0 0 13 * fri"),
        false,
        "20500101T090000Z",
        "20500513T000000Z",
    );
    // A day is sixteen periods of 90 minutes, so midnight UTC is a member.
    // 09:00 is the sixth after it and the next is 10:30.
    next(
        "temporal_cron_next_every",
        &cron("@every 90m"),
        false,
        "20500101T090000Z",
        "20500101T103000Z",
    );
    // A cron string, a calendar and an exclusion. The cron string is at
    // 09:00 EST on weekdays and the calendar at 17:00 EST on the 3rd. The
    // exclusion removes 09:00 on Monday the 3rd, so 17:00 that day is next.
    let third = |h| set(at_hour(h), Field::DayOfMonth, Range::value(3));
    let mixed = cron("0 9 * * mon-fri")
        .calendar(third(17))
        .unwrap()
        .exclude(third(9))
        .unwrap();
    next(
        "temporal_cron_next_mixed",
        &mixed,
        true,
        "20500101T090000Z",
        "20500103T220000Z",
    );

    let plan = nine.compile_in(zone.as_zone(), None).unwrap();
    let matches = || black_box(&plan).matches(black_box(hit), 100_000);
    assert_eq!(matches(), Ok(true));
    assert_eq!(plan.matches(tick("20500101T140001Z"), 100_000), Ok(false));
    bench("temporal_cron_matches_ny", matches);

    // Parsing keeps the text, so it allocates. The answer check reads the
    // parts back.
    let text = "CRON_TZ=America/New_York 0 9 * * mon-fri # weekdays";
    let parse = || CronString::parse(black_box(text));
    let parsed = parse().unwrap();
    assert_eq!(parsed.source(), text);
    assert_eq!(parsed.zone_name(), Some("America/New_York"));
    assert_eq!(parsed.comment(), "weekdays");
    bench("temporal_cron_parse", parse);

    // Compiling checks the zone name against the prefix and copies the
    // fields.
    let compile = || black_box(&nine).compile_in(black_box(zone.as_zone()), None);
    assert_eq!(
        compile().unwrap().next(tick("20500101T090000Z"), 100_000),
        Ok(Next::At(hit))
    );
    bench("temporal_cron_compile", compile);
}
