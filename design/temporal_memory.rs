//! Peak heap of a Temporal page. docs/temporal.md states the bound. This
//! test has its own binary because it replaces the global allocator, as
//! performance.rs does for its allocation counts.
use occura::recurrence::temporal::{Calendar, Field, Interval, Range, Spec};
use occura::recurrence::{Instant, Limits};

mod memory {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    // Each test runs on one thread and allocates and frees there, so the
    // counts of parallel tests stay apart. The cells need no destructor.
    thread_local! {
        static LIVE: Cell<isize> = const { Cell::new(0) };
        static PEAK: Cell<isize> = const { Cell::new(0) };
    }
    struct Meter;
    #[global_allocator]
    static METER: Meter = Meter;

    // SAFETY: forward unchanged pointers and layouts to System. Accounting
    // uses only allocation-free cells. Default realloc uses alloc + copy.
    unsafe impl GlobalAlloc for Meter {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            if !ptr.is_null() {
                let live = LIVE.get() + layout.size() as isize;
                LIVE.set(live);
                PEAK.set(PEAK.get().max(live));
            }
            ptr
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            LIVE.set(LIVE.get() - layout.size() as isize);
            unsafe { System.dealloc(ptr, layout) };
        }
    }
    /// The value of `f` and the most bytes it held at once.
    pub fn peak<T>(f: impl FnOnce() -> T) -> (T, usize) {
        let before = LIVE.get();
        PEAK.set(before);
        let value = f();
        (value, (PEAK.get() - before) as usize)
    }
}

const PAGE: usize = 65_536;
const INSTANT: usize = std::mem::size_of::<Instant>();

/// The first page of the spec in the years 2000 through 2099. Every spec
/// here has more occurrences than a page holds.
fn page_peak(name: &str, spec: &Spec, limits: Limits) -> usize {
    let plan = spec.compile().unwrap();
    let at = |s: &str| s.parse::<Instant>().unwrap();
    let window = at("20000101T000000Z")..at("21000101T000000Z");
    let start = std::time::Instant::now();
    let (page, peak) = memory::peak(|| plan.between(window, limits).unwrap());
    let time = start.elapsed();
    assert_eq!(page.items.len(), limits.items, "{name}");
    assert_eq!(page.more, page.items.last().copied(), "{name}");
    println!(
        "{name}: work {}, {} items, {} KiB, {time:?}",
        limits.work,
        limits.items,
        peak / 1024
    );
    peak
}

fn intervals(members: impl Iterator<Item = (u64, u64)>) -> Spec {
    members.fold(Spec::new(), |spec, (every, phase)| {
        spec.interval(Interval::new(every, phase).unwrap()).unwrap()
    })
}

/// Work of one unit per interval for each of the two rounds that a full
/// page takes. The page grows by doubling, which holds three pages at once,
/// and the merge holds a few words for each interval.
#[test]
fn interval_page_heap_does_not_grow_with_the_members() {
    for n in [1u64, 16, 128, 1024] {
        for (shape, spec) in [
            ("identical", intervals((0..n).map(|_| (1, 0)))),
            ("disjoint", intervals((0..n).map(|i| (n, i)))),
            ("overlapping", intervals((0..n).map(|i| (2 + i, 0)))),
        ] {
            for items in [100, PAGE] {
                let limits = Limits {
                    work: 2 * n as usize,
                    items,
                };
                let peak = page_peak(&format!("{n} {shape} intervals"), &spec, limits);
                let bound = 4 * INSTANT * (items + n as usize + 1);
                assert!(peak <= bound, "{n} {shape}: {peak} bytes over {bound}");
            }
        }
    }
}

/// Each calendar's own page is held while it is merged.
#[test]
fn calendar_page_heap_does_not_grow_with_the_members() {
    let dense = |seconds| {
        Calendar::daily()
            .with(Field::Hour, &[Range::span(0, 23)])
            .unwrap()
            .with(Field::Minute, &[Range::span(0, 59)])
            .unwrap()
            .with(Field::Second, &[seconds])
            .unwrap()
    };
    let n = 20;
    for (shape, step) in [("identical", 0), ("disjoint", 1)] {
        let spec = (0..n).fold(Spec::new(), |spec, i| {
            spec.calendar(dense(Range::new(i * step, 59, n))).unwrap()
        });
        let limits = Limits {
            work: 1_000_000,
            items: PAGE,
        };
        let peak = page_peak(&format!("{n} {shape} calendars"), &spec, limits);
        let bound = 12 * INSTANT * PAGE;
        assert!(peak <= bound, "{shape}: {peak} bytes over {bound}");
    }
}
