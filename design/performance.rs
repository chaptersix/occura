//! Single-threaded release benchmark. Run allocation counting separately
//! so the timing binary can use the default allocator.
mod native;
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::{
    Error, IanaZone, Instant, Limits, Next, Occurrences, RecurrenceSet, Schedule, PRE_TRANSITION,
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
        if name == "parse_daily" {
            let state = std::mem::size_of::<Schedule>()
                + std::mem::size_of::<occura::recurrence::Plan>()
                + live
                - l;
            assert!(state < 512, "simple schedule and plan use {state} bytes");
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
                | "set_next_excluded"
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
    let days = Schedule::parse("DTSTART:19900101T090000Z\nRRULE:FREQ=DAILY").unwrap();
    let days = days.compile().unwrap();
    let firsts = Cron::parse(Dialect::Kubernetes, "0 9 1 * *").unwrap();
    let firsts = firsts.compile().unwrap();
    let set = RecurrenceSet::new().include(&days).exclude(&firsts);
    let eve = tick("20491231T090000Z");
    let excluded = || black_box(&set).next(black_box(eve), 1000);
    assert_eq!(excluded(), Ok(Next::At(tick("20500102T090000Z"))));
    bench("set_next_excluded", excluded);
}
