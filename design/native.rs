//! Scoped C calling convention experiment. Never exported by the library.
#[cfg(test)]
mod tests {

    #[test]
    fn independent_status_per_request() {
        use super::*;
        use occura::recurrence::{IanaZone, Schedule, LITERAL_CLOCK};
        let zone = IanaZone::load("America/New_York").unwrap();
        let s = Schedule::parse("DTSTART;TZID=America/New_York:20251102T013000").unwrap();
        let p = s.compile_in(zone.as_zone(), LITERAL_CLOCK).unwrap();
        let earlier = "20251102T053000Z"
            .parse::<Instant>()
            .unwrap()
            .unix_seconds();
        let mut batch = [Request {
            after: earlier,
            work: 5,
        }; WIDTH];
        batch[1].after += 3600;
        batch[2].work = 0;
        batch[3].after = i64::MAX;
        let out = call_batch(&p, batch);
        assert_eq!(
            out[0],
            Reply {
                code: AT,
                seconds: earlier + 3600
            }
        );
        assert_eq!(out[1].code, EXHAUSTED);
        assert_eq!(out[2].code, BUDGET);
        assert_eq!(out[3].code, RANGE);
        for (q, r) in batch.into_iter().zip(out) {
            assert_eq!(call(&p, q), r)
        }
        let empty = Schedule::default();
        assert_eq!(call(&empty.compile().unwrap(), batch[0]).code, EMPTY);
    }
}

use core::ffi::c_void;
use occura::recurrence::{Error, Instant, Next, Plan};

pub const WIDTH: usize = 16;
const AT: u32 = 0;
const EMPTY: u32 = 1;
const EXHAUSTED: u32 = 2;
const BUDGET: u32 = 3;
const RANGE: u32 = 4;
const MISSING: u32 = 5;
const REPEATED: u32 = 6;
const OTHER: u32 = 7;
const PANIC: u32 = 8;

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Request {
    pub after: i64,
    pub work: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Reply {
    pub seconds: i64,
    pub code: u32,
}
#[repr(C)]
struct Batch([Request; WIDTH]);
#[repr(C)]
struct Results([Reply; WIDTH]);

fn evaluate(plan: &Plan<'_>, q: Request) -> Reply {
    let code = match Instant::from_unix(q.after).and_then(|t| plan.next(t, q.work as usize)) {
        Ok(Next::At(t)) => {
            return Reply {
                seconds: t.unix_seconds(),
                code: AT,
            }
        }
        Ok(Next::Exhausted) => EXHAUSTED,
        Ok(Next::KnownEmpty) => EMPTY,
        Err(Error::BudgetExceeded) => BUDGET,
        Err(Error::OutOfRange) => RANGE,
        Err(Error::MissingTime) => MISSING,
        Err(Error::RepeatedTime) => REPEATED,
        Err(_) => OTHER,
    };
    Reply { seconds: 0, code }
}

const FAILURE: Reply = Reply {
    seconds: 0,
    code: PANIC,
};

// Safety: the private wrappers pass a live, shared Plan for this synchronous call.
// Neither function stores the pointer or passes it to another thread.
#[inline(never)]
unsafe extern "C" fn one(ptr: *const c_void, q: Request) -> Reply {
    // SAFETY: the caller lends an aligned Plan through the call.
    let plan = unsafe { &*ptr.cast::<Plan<'_>>() };
    std::panic::catch_unwind(|| evaluate(plan, q)).unwrap_or(FAILURE)
}
#[inline(never)]
unsafe extern "C" fn batch(ptr: *const c_void, req: Batch) -> Results {
    // SAFETY: same scoped borrow as one.
    let plan = unsafe { &*ptr.cast::<Plan<'_>>() };
    Results(
        std::panic::catch_unwind(|| req.0.map(|q| evaluate(plan, q))).unwrap_or([FAILURE; WIDTH]),
    )
}
pub fn call(p: &Plan<'_>, q: Request) -> Reply {
    // SAFETY: p and everything it borrows live through the synchronous call.
    unsafe { one(core::ptr::from_ref(p).cast(), q) }
}
pub fn call_batch(p: &Plan<'_>, q: [Request; WIDTH]) -> [Reply; WIDTH] {
    // SAFETY: p and everything it borrows live through the synchronous call.
    unsafe { batch(core::ptr::from_ref(p).cast(), Batch(q)).0 }
}
