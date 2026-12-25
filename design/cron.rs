//! Conformance vectors and differential properties for `occura::recurrence::cron`.
//!
//! `cron_reference.rs` is an independent model of `docs/cron.md`. The vectors
//! below spell out expected results literally and check both the model and
//! Occura against them. The properties compare the two on generated input.
#[path = "cron_reference.rs"]
#[allow(dead_code)]
mod cron_reference;
#[allow(dead_code)]
mod kit;

use cron_reference as r;
use kit::instant as inst;
use occura::recurrence::cron::{Cron, Dialect as OD};
use occura::recurrence::{
    Error, Gap, IanaZone, Limits, LocalDateTime, Next, Overlap, Policy, Transition, Zone,
    PRE_TRANSITION,
};

type T = (i32, u32, u32, u32, u32, u32);

const WORK: usize = 10_000_000;

/// Set CRON_MODEL_ONLY=1 to run the vectors against the model alone.
fn model_only() -> bool {
    std::env::var_os("CRON_MODEL_ONLY").is_some()
}

fn od(d: r::Dialect) -> OD {
    match d {
        r::Dialect::Posix => OD::Posix2017,
        r::Dialect::Vixie => OD::Vixie,
        r::Dialect::Quartz => OD::Quartz,
        r::Dialect::EventBridge => OD::EventBridge,
        r::Dialect::Kubernetes => OD::Kubernetes,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Ok,
    Inv,
    Uns,
    Lim,
    Other,
}

fn ref_class(d: r::Dialect, s: &str) -> Class {
    match r::RefCron::parse(d, s) {
        Ok(_) => Class::Ok,
        Err(r::RefError::Invalid) => Class::Inv,
        Err(r::RefError::Unsupported) => Class::Uns,
        Err(r::RefError::InputLimit) => Class::Lim,
        Err(_) => Class::Other,
    }
}
fn occ_class(d: r::Dialect, s: &str) -> Class {
    match Cron::parse(od(d), s) {
        Ok(_) => Class::Ok,
        Err(Error::Invalid(_)) => Class::Inv,
        Err(Error::Unsupported(_)) => Class::Uns,
        Err(Error::InputLimit) => Class::Lim,
        Err(_) => Class::Other,
    }
}

fn ldt(t: T) -> LocalDateTime {
    LocalDateTime::new(t.0, t.1 as u8, t.2 as u8, t.3 as u8, t.4 as u8, t.5 as u8).unwrap()
}
fn ldt_tuple(l: LocalDateTime) -> T {
    let (y, mo, d) = l.date();
    let (h, mi, s) = l.time();
    (y, mo.into(), d.into(), h.into(), mi.into(), s.into())
}
fn nd(t: T) -> chrono::NaiveDateTime {
    r::ymdhms(t.0, t.1, t.2, t.3, t.4, t.5)
}
fn nd_tuple(t: chrono::NaiveDateTime) -> T {
    use chrono::{Datelike, Timelike};
    (
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
    )
}
fn secs(t: T) -> i64 {
    r::utc_secs(t.0, t.1, t.2, t.3, t.4, t.5)
}
// ------------------------------------------------------------------ vectors

/// Both the model and Occura must classify `text` as `want`.
fn classify(d: r::Dialect, text: &str, want: Class) {
    assert_eq!(ref_class(d, text), want, "reference {d:?} {text:?}");
    if model_only() {
        return;
    }
    assert_eq!(occ_class(d, text), want, "occura {d:?} {text:?}");
}

/// Successive strict successors of `after`, in labels (UTC plans read the
/// labels as instants). `ends` asserts nothing follows the last label.
fn series(d: r::Dialect, text: &str, after: T, expected: &[T], ends: bool) {
    let rc =
        r::RefCron::parse(d, text).unwrap_or_else(|e| panic!("reference rejects {text:?}: {e:?}"));
    // Model.
    let far = nd((9999, 12, 31, 23, 59, 59));
    let mut cur = nd(after);
    let mut got = Vec::new();
    for _ in expected {
        let horizon = r::add_days(cur, 366 * 450).min(far);
        match rc.next_local(cur, horizon) {
            Some(n) => {
                got.push(nd_tuple(n));
                cur = n;
            }
            None => break,
        }
    }
    assert_eq!(got, expected, "reference {d:?} {text:?}");
    if ends {
        assert_eq!(rc.next_local(cur, far), None, "reference end {text:?}");
    }
    if model_only() {
        return;
    }
    // Occura, civil labels.
    let c = Cron::parse(od(d), text).unwrap_or_else(|e| panic!("occura rejects {text:?}: {e:?}"));
    let mut cur = ldt(after);
    for want in expected {
        let n = c
            .next_local(cur, WORK)
            .unwrap()
            .unwrap_or_else(|| panic!("occura {text:?}: nothing after {cur:?}, wanted {want:?}"));
        assert_eq!(ldt_tuple(n), *want, "occura {text:?} after {cur:?}");
        assert!(c.matches_local(n), "occura {text:?} matches {want:?}");
        cur = n;
    }
    if ends {
        assert_eq!(
            c.next_local(cur, WORK).unwrap(),
            None,
            "occura end {text:?}"
        );
    }
    // Occura, UTC plan.
    let plan = c.compile().unwrap();
    let mut cur = inst(secs(after));
    for want in expected {
        match plan.next(cur, WORK).unwrap() {
            Next::At(i) => {
                assert_eq!(i.unix_seconds(), secs(*want), "occura plan {text:?}");
                cur = i;
            }
            other => panic!("occura plan {text:?}: {other:?} after {cur:?}"),
        }
        assert!(plan.matches(cur, WORK).unwrap());
    }
    if ends {
        assert!(matches!(
            plan.next(cur, WORK).unwrap(),
            Next::Exhausted | Next::KnownEmpty
        ));
    }
}

fn policy(p: Option<(Gap, Overlap)>) -> Option<Policy> {
    p.map(|(gap, overlap)| Policy {
        gap,
        overlap,
        ..PRE_TRANSITION
    })
}
fn rpolicy(p: Option<(Gap, Overlap)>) -> Option<r::RPolicy> {
    p.map(|(g, o)| r::RPolicy {
        gap: match g {
            Gap::Skip => r::RGap::Skip,
            Gap::ShiftForward => r::RGap::ShiftForward,
            Gap::ShiftBackward => r::RGap::ShiftBackward,
            Gap::Transition => r::RGap::Transition,
            Gap::Error => r::RGap::Error,
        },
        overlap: match o {
            Overlap::Earlier => r::ROverlap::Earlier,
            Overlap::Later => r::ROverlap::Later,
            Overlap::Both => r::ROverlap::Both,
            Overlap::Skip => r::ROverlap::Skip,
            Overlap::Error => r::ROverlap::Error,
        },
    })
}

/// Every UTC instant in `[from, to)` for a zoned plan, spelled out.
fn zoned(
    d: r::Dialect,
    text: &str,
    zone: &str,
    pol: Option<(Gap, Overlap)>,
    from: T,
    to: T,
    expected: &[T],
) {
    let (lo, hi) = (secs(from), secs(to));
    let want: Vec<i64> = expected.iter().map(|t| secs(*t)).collect();
    let rc = r::RefCron::parse(d, text).unwrap();
    let rz = r::RefZone::load(zone, lo, hi);
    assert_eq!(
        rc.zoned_instants(&rz, rpolicy(pol), lo, hi).unwrap(),
        want,
        "reference {text:?} in {zone}"
    );
    if model_only() {
        return;
    }
    let c = Cron::parse(od(d), text).unwrap();
    let z = IanaZone::load(zone).unwrap();
    let plan = c.compile_in(z.as_zone(), policy(pol)).unwrap();
    let limits = Limits {
        work: WORK,
        items: 1000,
    };
    assert_eq!(
        kit::pages(&plan, &(lo..hi), limits),
        want,
        "occura {text:?} in {zone}"
    );
    let (got, _) = kit::walk(&plan, lo - 1, i64::MAX, want.len(), WORK);
    assert_eq!(got, want, "occura next {text:?} in {zone}");
    kit::membership(
        &plan,
        &(lo..hi),
        want.iter().copied(),
        |_| true,
        WORK,
        &format!("occura {text:?} in {zone}"),
    );
}

const SKIP_BOTH: Option<(Gap, Overlap)> = Some((Gap::Skip, Overlap::Both));

#[test]
fn posix_acceptance() {
    use r::Dialect::Posix as P;
    let ok = [
        "* * * * *",
        "0 0 1 6 5",
        "59 23 31 12 6",
        "0-59 0-23 1-31 1-12 0-6",
        "05 00 01 06 05",
        "1,2,3 4-5,9 * * 0,6",
        " \t0 0 * * *\t ",
        "0 0 31 2 *",
    ];
    for s in ok {
        classify(P, s, Class::Ok);
    }
    let inv = [
        "* * * * 7",
        "*/5 * * * *",
        "* * * JAN *",
        "* * * * SUN",
        "@daily",
        "* * * 0 *",
        "* * 0 * *",
        "60 * * * *",
        "* 24 * * *",
        "* * 32 * *",
        "* * * 13 *",
        "1,*,3 * * * *",
        "0 0 * *",
        "0 0 * * * *",
        "1,,2 * * * *",
        ",1 * * * *",
        "1-2-3 * * * *",
        "a * * * *",
        "? * * * *",
        "L * * * *",
        "* * * * 7-1",
        "",
        "   ",
        "-1 * * * *",
        "+1 * * * *",
    ];
    for s in inv {
        classify(P, s, Class::Inv);
    }
    for s in [
        "5-1 * * * *",
        "* 23-0 * * *",
        "* * 31-1 * *",
        "* * * 12-1 *",
        "* * * * 6-0",
    ] {
        classify(P, s, Class::Uns);
    }
    classify(P, &format!("0 0 * * *{}", " ".repeat(1015)), Class::Ok);
    classify(P, &format!("0 0 * * *{}", " ".repeat(1016)), Class::Lim);
}

#[test]
fn vixie_acceptance() {
    use r::Dialect::Vixie as V;
    let ok = [
        "* * * * *",
        "*/15 0-6 1,15 JAN-MAR mon-fri",
        "0 0 * * 7",
        "0 0 * * 0-7",
        "0 0 31 2 *",
        "0 0 * jan-mar *",
        "5-5/10 * * * *",
        "*/59 * * * *",
        "0-10/10 * * * *",
        "* * */30 * *",
        "0 0 * * */7",
        "0 0 * * sUn",
        "00 00 01 01 00",
        "@yearly",
        "@annually",
        "@monthly",
        "@weekly",
        "@daily",
        "@midnight",
        "@hourly",
        "0 0 1-31/2 * *",
        "30 4 1,15 * 5",
    ];
    for s in ok {
        classify(V, s, Class::Ok);
    }
    let inv = [
        "*/0 * * * *",
        "5/15 * * * *",
        "0 0 * 0 *",
        "0 0 0 * *",
        "60 * * * *",
        "* 24 * * *",
        "* * 32 * *",
        "* * * 13 *",
        "* * * * 8",
        "* * * * 2147483647",
        "* * L * *",
        "* * W * *",
        "* * * * MONDAY",
        "* * * * MO",
        "* * * * FOO",
        "* * * JANUARY *",
        "@Daily",
        "@every 5m",
        "@daily extra",
        "@foo",
        "* * * *",
        "* * * * * *",
        "1,,2 * * * *",
        ",1 * * * *",
        "1, * * * *",
        "1- * * * *",
        "-1 * * * *",
        "*/ * * * *",
        "*/x * * * *",
        "*/5x * * * *",
        "*/5x; * * * *",
        "5L * * * *",
        "JAN * * * *",
        "* * * * 1-5/MON",
        "* * * * 7-0/0",
        // Invalid outranks Unsupported.
        "1;2 L * * *",
        "99;1 * * * *",
        "1-99-2 * * * *",
        "1- * * * *;",
        "*/; * * * *",
        "1-; * * * *",
        "$ * * * *",
        "? * * * *",
        "; * * * *",
        "# * * * *",
        "5-1 60 * * *",
    ];
    for s in inv {
        classify(V, s, Class::Inv);
    }
    let uns = [
        "@reboot",
        "5-1 * * * *",
        "* 22-2 * * *",
        "* * * * fri-mon",
        "0-10/20 * * * *",
        "*/60 * * * *",
        "* * */31 * *",
        "* * * */12 *",
        "* * * * */8",
        "*5 * * * *",
        "*-5 * * * *",
        "1;2 * * * *",
        "~ * * * *",
        "*/2/3 * * * *",
        "* * $ * *",
        "1-2-3 * * * *",
        "1-2/3-4 * * * *",
        "** * * * *",
        "1;x * * * *",
        "*/5; * * * *",
        "* * * * 1#2",
        "1# * * * *",
        "* * * * 00000000000",
        "* * * * 2147483648",
        "* * * * 99999999999",
        "* * * * *;",
    ];
    for s in uns {
        classify(V, s, Class::Uns);
    }
}

#[test]
fn quartz_acceptance() {
    use r::Dialect::Quartz as Q;
    let ok = [
        "0 0 12 * * ?",
        "0 15 10 ? * *",
        "0 15 10 ? * MON-FRI",
        "0 0/5 14,18 * * ?",
        "0 0 12 ? * 6#3",
        "0 0 12 L * ?",
        "0 15 10 ? * 6L 2002-2005",
        "0 */0 * * * ?",
        "0 5/0 * * * ?",
        "0 0 12 1/5 * ?",
        "0 0 0 ? jan mon",
        "0 0 0 L-2 * ?",
        "0 0 0 L-27 * ?",
        "0 0 0 LW * ?",
        "0 0 0 15W * ?",
        "0 0 0 28W * ?",
        "0 0 0 ? * L",
        "0 0 0 ? * FRIL",
        "0 0 0 ? * FRI#2",
        "0 0 0 ? * FRI-MON",
        "0 0 0 14-6 * ?",
        "0 0 22-2 * * ?",
        "0 50-10 * * * ?",
        "0 0 0 ? NOV-FEB *",
        "0 0 0 1 1 ? 2030-2032",
        "0 0 0 1 1 ? 1970",
        "0 0 0 1 1 ? 2199",
        "0 0 0 1 1 ? */3",
        "0 0 0 1 7/6 ?",
        "0 0 0 ? * */2",
    ];
    for s in ok {
        classify(Q, s, Class::Ok);
    }
    let inv = [
        "0 0 12 * * *",
        "0 0 12 ? * ?",
        "0 0 12 ?",
        "0 0 12 ? *",
        "0 60 * * * ?",
        "60 0 * * * ?",
        "0 0 24 * * ?",
        "0 0 0 0 * ?",
        "0 0 0 32 * ?",
        "0 0 0 * 0 ?",
        "0 0 0 ? 13 *",
        "0 0 0 ? * 8",
        "0 0 0 ? * 0",
        "0 0 0 ? * 8L",
        "0 0 0 ? * 0L",
        "0 0 0 ? * 6#6",
        "0 0 0 ? * 6#0",
        "0 0 0 ? * 8#1",
        "0 0 0 40W * ?",
        "0 0 0 32W * ?",
        "0 0 0 0W * ?",
        "0 0 0 L-31 * ?",
        "0 0 0 L-40 * ?",
        "0 */60 * * * ?",
        "0 0 */24 * * ?",
        "0 0 0 */32 * ?",
        "0 0 0 ? */13 *",
        "0 0 0 ? * */8",
        "0 0 0 1/32 * ?",
        "0 0 0 ? * MO",
        "0 0 0 ? * FOO",
        "0 0 0 ? FOO *",
        "0 0 0 ? * 1,,2",
        "0 0 0 ? * ,1",
        "0 0 0 ?,1 * *",
        "0 0 0 ?/2 * *",
        "0 ? 0 1 * ?",
        "0 0 0 1 * ? ?",
        "0 0 0 $ * ?",
        "0 0 0 1 * ?;",
        "0 0 0 ? * 1-",
        "0 0 0 ? * -1",
        "0 0 0 ? * 1-2-3",
        "0 0 0 ? * */",
        "0 0 0 1 1 ? 2030-2020",
        "0 0 0 ? * 1/x",
        "0 0 0 ? * MON/MON",
        "0 0 0 ? * MON-6",
        "0 0 0 ? 1-MAR *",
        // Invalid outranks Unsupported.
        "0 0 0 ? * MONDAY,8",
        "0 0 0 31W,99 * ?",
        "0 0 0 L-x * ?",
        "0 0 0 ? * --,6L",
    ];
    for s in inv {
        classify(Q, s, Class::Inv);
    }
    let uns = [
        "0 0 0 ? * 1-5/0",
        "0 0-30/0 * * * ?",
        "0 0 22-2/2 * * ?",
        "0 0 0 ? * FRI-MON/2",
        "0 0 0 ? * MON-FRI/2",
        "0 0 0 ? JAN/2 *",
        "0 0 0 ? * MONDAY",
        "0 0 0 ? JANUARY *",
        "0 0 0 L-0 * ?",
        "0 0 0 L-28 * ?",
        "0 0 0 L-30 * ?",
        "0 0 0 29W * ?",
        "0 0 0 31W * ?",
        "0 0 0 15W,20W * ?",
        "0 0 0 10-12W * ?",
        "0 0 0 L,15 * ?",
        "0 0 0 15,L * ?",
        "0 0 0 LW,15 * ?",
        "0 0 0 L-3W * ?",
        "0 0 0 ? * 6L,2",
        "0 0 0 ? * L,6",
        "0 0 0 ? * 3#1,6#3",
        "0 0 0 ? * L#2",
        "0 0 0 ? * 6L#2",
        "0 0 0 ? * 6#2L",
        "0 0 0 ? * 6#x",
        "0 0 0 ? * 1-2#3",
        "0 0 L 1 * ?",
        "0 0 0 1 W ?",
        "0 0 0 # * ?",
        "0 0 0 1 1 ? 2200",
        "0 0 0 1 1 ? 1969",
        "0 0 0 1 1 ? */0",
        "0 0 0 1 1 ? 2000/0",
        "0 0 0 1 1 ? 2030 *",
        "0 0 0 1 1 ? 2030 * *",
    ];
    for s in uns {
        classify(Q, s, Class::Uns);
    }
}

#[test]
fn eventbridge_acceptance() {
    use r::Dialect::EventBridge as E;
    let ok = [
        "cron(0 10 * * ? *)",
        "0 10 * * ? *",
        "cron(0 18 ? * MON-FRI *)",
        "cron(0/5 8-17 ? * MON-FRI *)",
        "cron(0/30 20-2 ? * MON-FRI *)",
        "cron(15 10 ? * 6L 2019-2022)",
        "cron(0 12 15W * ? *)",
        "cron(0 0 L * ? *)",
        "cron(0 0 ? * 2#1 *)",
        "cron(0 0 ? * FRIL *)",
        "cron(1/10 * * * ? *)",
        "cron(0 0 1 JAN,JUL ? 2024/2)",
        "  cron(0 10 * * ? *)  ",
    ];
    for s in ok {
        classify(E, s, Class::Ok);
    }
    let inv = [
        "cron(0 10 * * * *)",
        "cron(0 10 ? * * * x)",
        "cron(0 10 * * ?)",
        "cron(0 10 * * ? * *)",
        "cron(0 10 * * ? *",
        "cron (0 10 * * ? *)",
        "CRON(0 10 * * ? *)",
        "cron(0 10 * * ? 1969)",
        "cron(0 10 * * ? 2200)",
        "cron(60 10 * * ? *)",
        "cron(0 24 * * ? *)",
        "cron(0 10 ? * 8 *)",
        "cron(0 10 ? * mon 99)",
        "cron(0 10 ? * mon 2200)",
        "cron(0 10 ? * 8L *)",
        "cron(0 10 ? * 6#6 *)",
        "cron(0 10 0W * ? *)",
        "cron(0 10 ? * MO *)",
        "cron(? 10 * * ? *)",
        "cron(0 10 * * ? ?)",
        "cron(0 10 $ * ? *)",
        "cron(0 10 * * ? 2030-2020x)",
        "cron(0 10 1,,2 * ? *)",
        "cron(0 10 1 * ? 2030, )",
    ];
    for s in inv {
        classify(E, s, Class::Inv);
    }
    let uns = [
        "cron(0 10 ? * ? *)",
        "cron(0 10 * * ? */0)",
        "cron(0/0 10 * * ? *)",
        "cron(0/60 10 * * ? *)",
        "cron(0 10 */32 * ? *)",
        "cron(0 10 ? * FRI-MON *)",
        "cron(0 10 ? 11-2 * *)",
        "cron(0 10 20-2 * ? *)",
        "cron(0 10 L-3 * ? *)",
        "cron(0 10 LW * ? *)",
        "cron(0 10 29W * ? *)",
        "cron(0 10 15W,20W * ? *)",
        "cron(0 10 L,15 * ? *)",
        "cron(0 10 ? * 6L,2 *)",
        "cron(0 10 ? * mon-fri *)",
        "cron(0 10 ? * Mon *)",
        "cron(0 10 ? jan * *)",
        "cron(0 22-2/2 ? * * *)",
        "cron(0 10 ? * MONDAY *)",
    ];
    for s in uns {
        classify(E, s, Class::Uns);
    }
}

/// Special tokens, near misses of them, and values beside them (issue 29).
/// Each class follows from the rules after the special forms in the profile.
#[test]
fn special_token_classes() {
    let quartz_invalid = [
        "0 0 XL ? * 2",
        "0 0 LON ? * 2",
        "0 0 0 ? * JULL",
        "0 0 0 ? * */XL",
        "0 0 0 ? * */JUL",
        "0 0 0 ? * MONDAYL#0",
        "0 0 -# ? * 2",
        "0 0 -L ? * 2",
        "0 0 L/ ? * 2",
        "0 0 /# ? * 2",
        "0 0 FOO/2#2 ? * 2",
        "0 0 0 ? L/* 2",
        "0 0 0 ? L/JAN 2",
        "0 0 0 ? 2-JAN/L 2",
        "0 0 12 ? * 1 2030-2020/L",
        "0 0 0 ? * MONDAY#6",
        "0 0 0 ? WL 2",
        "0 0 0 ? WW 2",
        "0 0 0 ? LL 2",
        "0 0 0 ? * 0LL",
        "0 0 0 1LW * ?",
        "0 30 1 LW*- * ?",
        "0 30 L1 W * ?",
        "0 30 1 HW * ?",
        "0 30 1 aW * ?",
        "L L L L0 4 ?",
        "0 0 0 ? */JANL 2",
        "0 0 0 ? */L-1 2",
        "0 0 0 ? * 1/-L",
        "00   */7JUL #  ? * 1 71UU0#3",
        "0 0 0 ? W* 2",
        "0 0 0 ? *XL 2",
        "0 0 0 ? *L 2",
        "0 0 0 ? *-W 2",
        "0 0 2-2-2 ? * 2",
        "0 0 2/2/L ? * 2",
        "0 0 0 ? * CAL-#",
        "0 0 0 ? * WW/#",
        "0 0 ?/# ? * 2",
        "0 0 0 1 1 ? 2300-2020",
        "0 0 0 1 1 ? 2020-1969",
        "0 0 0 ? * #/WL",
        "0 0 0 ? * S#2",
        "0 0 0 ? * A#2",
        "0 0 0 ? * W6#3",
        "0 0 0 ? * XL#2",
        "5 0 12 ? * 3THU#3",
    ];
    for s in quartz_invalid {
        classify(r::Dialect::Quartz, s, Class::Inv);
    }
    let quartz_unsupported = [
        "0 0 0 ? * MONDAY#2",
        "0 0 2-L-2 ? * 2",
        "0 0 0 ? #0 2",
        "0 0 0 ? #99 2",
        "0 0 0 ? 2#99 2",
        "0 0 0 ? * W#0",
        "0 0 0 ? L/0 2",
        "0 0 ?# ? * 2",
        "0 0 0 1 1 ? 2199-2200",
        "0 0 0 ? L/99 2",
    ];
    for s in quartz_unsupported {
        classify(r::Dialect::Quartz, s, Class::Uns);
    }
    let eventbridge_invalid = [
        "0 0 ? * 2 1/1#1",
        "0 0 ? * L/2 *",
        "0 0 ? * MONDAY/2 *",
        "0 0 ? * 2#1/2 *",
        "0 0 ? WL 2 *",
        "0 0 W* * ? *",
    ];
    for s in eventbridge_invalid {
        classify(r::Dialect::EventBridge, s, Class::Inv);
    }
    let eventbridge_unsupported = [
        "0 0 ? L/99 2 *",
        "0 0 ? * 2 L/1",
        "0 0 3-L-8/15 * ? *",
        "0 0 ? * W#0 *",
    ];
    for s in eventbridge_unsupported {
        classify(r::Dialect::EventBridge, s, Class::Uns);
    }
}

#[test]
fn kubernetes_acceptance() {
    use r::Dialect::Kubernetes as K;
    let ok = [
        "*/5 * * * *",
        "0 0 * * ?",
        "? ? ? ? ?",
        "1,,2 * * * *",
        "+5 * * * *",
        "5/15 * * * *",
        "0 0 1 jan-mar Mon",
        "0 0 * * Sun",
        "0 0 * * sun",
        "0 0 * * SUN",
        "0 0 1-31/60 * *",
        "000000000000000005 * * * *",
        "0000000000000000000000005 * * * *",
        "  0  0 \t * * * ",
        "0\u{00A0}0 * * *",
        "0\u{3000}0 * * *",
        "0 0 * * 0-6",
        "@yearly",
        "@annually",
        "@monthly",
        "@weekly",
        "@daily",
        "@midnight",
        "@hourly",
        "0 0 31 2 *",
        "*/1 */1 */1 */1 */1",
    ];
    for s in ok {
        classify(K, s, Class::Ok);
    }
    let inv = [
        "* * * * 7",
        "0 0 * * 0-7",
        "*/0 * * * *",
        "15/0 * * * *",
        "5-1 * * * *",
        "1-5-7 * * * *",
        "*/2/3 * * * *",
        "-5 * * * *",
        "0x5 * * * *",
        "* * 0 * *",
        "* * * 0 *",
        "60 * * * *",
        "@Daily",
        "@reboot",
        "@foo",
        "@every",
        "@daily ",
        " @daily",
        "@daily @daily",
        "* * * *",
        "* * * * * *",
        "TZ=UTC 0 0 * * *",
        "CRON_TZ=UTC 0 0 * * *",
        "0 0 * * * TZ",
        "** * * * *",
        "*5 * * * *",
        "*/ * * * *",
        "*/-1 * * * *",
        "1- * * * *",
        "a * * * *",
        "* * * * MONDAY",
        "5-1 TZ * * *",
        "*-5 99 * * *",
        "JAN * * * *",
        "L * * * *",
    ];
    for s in inv {
        classify(K, s, Class::Inv);
    }
    let uns = [
        "@every 1h",
        "@every 1h30m",
        "@every ",
        ", * * * *",
        ",, * * * *",
        "*-5 * * * *",
        "?-3 * * * *",
        "*-5/2 * * * *",
    ];
    for s in uns {
        classify(K, s, Class::Uns);
    }
}

#[test]
fn input_limit_precedes_everything() {
    for d in r::ALL_DIALECTS {
        let big = "x".repeat(1025);
        classify(d, &big, Class::Lim);
        classify(d, "", Class::Inv);
    }
}

#[test]
fn debian_man_examples() {
    // `30 4 1,15 * 5`: the 1st, the 15th and every Friday. July 2012 starts
    // on a Sunday.
    series(
        r::Dialect::Vixie,
        "30 4 1,15 * 5",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 4, 30, 0),
            (2012, 7, 6, 4, 30, 0),
            (2012, 7, 13, 4, 30, 0),
            (2012, 7, 15, 4, 30, 0),
            (2012, 7, 20, 4, 30, 0),
            (2012, 7, 27, 4, 30, 0),
            (2012, 8, 1, 4, 30, 0),
            (2012, 8, 3, 4, 30, 0),
        ],
        false,
    );
    // `0 0 */2 * sun`: the first character `*` starts an AND, so Sundays
    // that fall on odd dates.
    series(
        r::Dialect::Vixie,
        "0 0 */2 * sun",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 15, 0, 0, 0),
            (2012, 7, 29, 0, 0, 0),
            (2012, 8, 5, 0, 0, 0),
            (2012, 8, 19, 0, 0, 0),
            (2012, 9, 9, 0, 0, 0),
            (2012, 9, 23, 0, 0, 0),
        ],
        false,
    );
    // `0 0 1-31/2 * sun` has no leading star, so it ORs: odd dates and Sundays.
    series(
        r::Dialect::Vixie,
        "0 0 1-31/2 * sun",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 3, 0, 0, 0),
            (2012, 7, 5, 0, 0, 0),
            (2012, 7, 7, 0, 0, 0),
            (2012, 7, 8, 0, 0, 0),
            (2012, 7, 9, 0, 0, 0),
        ],
        false,
    );
    // `0 0 * * 0-7` is every day, with Sunday written twice.
    series(
        r::Dialect::Vixie,
        "0 0 * * 0-7",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 2, 0, 0, 0),
            (2012, 7, 3, 0, 0, 0),
        ],
        false,
    );
    // `5-7` in the weekday field covers Friday, Saturday and Sunday.
    series(
        r::Dialect::Vixie,
        "0 0 * * 5-7",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 6, 0, 0, 0),
            (2012, 7, 7, 0, 0, 0),
            (2012, 7, 8, 0, 0, 0),
            (2012, 7, 13, 0, 0, 0),
        ],
        false,
    );
    // `@weekly` is Sunday midnight; `@monthly` the 1st.
    series(
        r::Dialect::Vixie,
        "@weekly",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 7, 8, 0, 0, 0)],
        false,
    );
    series(
        r::Dialect::Vixie,
        "@monthly",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 8, 1, 0, 0, 0)],
        false,
    );
    series(
        r::Dialect::Vixie,
        "@hourly",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 7, 1, 1, 0, 0)],
        false,
    );
    // A step beginning at the field minimum: day of month `*/10` is 1, 11, 21, 31.
    series(
        r::Dialect::Vixie,
        "0 0 */10 * *",
        (2012, 7, 20, 0, 0, 0),
        &[
            (2012, 7, 21, 0, 0, 0),
            (2012, 7, 31, 0, 0, 0),
            (2012, 8, 1, 0, 0, 0),
            (2012, 8, 11, 0, 0, 0),
        ],
        false,
    );
    // A day that does not exist in a month never matches.
    series(
        r::Dialect::Vixie,
        "0 0 31 * *",
        (2012, 1, 1, 0, 0, 0),
        &[
            (2012, 1, 31, 0, 0, 0),
            (2012, 3, 31, 0, 0, 0),
            (2012, 5, 31, 0, 0, 0),
            (2012, 7, 31, 0, 0, 0),
            (2012, 8, 31, 0, 0, 0),
            (2012, 10, 31, 0, 0, 0),
            (2012, 12, 31, 0, 0, 0),
            (2013, 1, 31, 0, 0, 0),
        ],
        false,
    );
}

#[test]
fn posix_day_rule() {
    // `0 0 1 6 5` by the standard's text: June 1st, or any Friday of any
    // month. 2013-06-01 is a Saturday and 2013-05-31 a Friday.
    series(
        r::Dialect::Posix,
        "0 0 1 6 5",
        (2013, 5, 29, 0, 0, 0),
        &[
            (2013, 5, 31, 0, 0, 0),
            (2013, 6, 1, 0, 0, 0),
            (2013, 6, 7, 0, 0, 0),
            (2013, 6, 14, 0, 0, 0),
            (2013, 6, 21, 0, 0, 0),
            (2013, 6, 28, 0, 0, 0),
            (2013, 7, 5, 0, 0, 0),
        ],
        false,
    );
    // The Vixie family computes month AND (day OR weekday): June only.
    series(
        r::Dialect::Vixie,
        "0 0 1 6 5",
        (2013, 5, 29, 0, 0, 0),
        &[
            (2013, 6, 1, 0, 0, 0),
            (2013, 6, 7, 0, 0, 0),
            (2013, 6, 14, 0, 0, 0),
            (2013, 6, 21, 0, 0, 0),
            (2013, 6, 28, 0, 0, 0),
            (2014, 6, 1, 0, 0, 0),
            (2014, 6, 6, 0, 0, 0),
        ],
        false,
    );
    // Month restricted, day of month `*`, weekday restricted: the standard's
    // last sentence applies the OR to (month AND any day) or weekday.
    series(
        r::Dialect::Posix,
        "0 0 * 6 5",
        (2013, 5, 29, 0, 0, 0),
        &[
            (2013, 5, 31, 0, 0, 0),
            (2013, 6, 1, 0, 0, 0),
            (2013, 6, 2, 0, 0, 0),
        ],
        false,
    );
    // Month and day of month `*`: weekday alone.
    series(
        r::Dialect::Posix,
        "0 0 * * 5",
        (2013, 5, 29, 0, 0, 0),
        &[(2013, 5, 31, 0, 0, 0), (2013, 6, 7, 0, 0, 0)],
        false,
    );
    // Weekday `*`: month AND day of month.
    series(
        r::Dialect::Posix,
        "0 0 1 6 *",
        (2013, 5, 29, 0, 0, 0),
        &[(2013, 6, 1, 0, 0, 0), (2014, 6, 1, 0, 0, 0)],
        false,
    );
    // Day of month restricted, weekday restricted: OR.
    series(
        r::Dialect::Posix,
        "30 4 1,15 * 5",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 4, 30, 0),
            (2012, 7, 6, 4, 30, 0),
            (2012, 7, 13, 4, 30, 0),
            (2012, 7, 15, 4, 30, 0),
        ],
        false,
    );
}

#[test]
fn robfig_day_rule() {
    // `* * */10 * Sun` is true on Sunday 2012-07-15 although 15 is not in
    // {1, 11, 21, 31}: `*/10` clears the star bit, so the fields are ORed.
    series(
        r::Dialect::Kubernetes,
        "0 0 */10 * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 8, 0, 0, 0),
            (2012, 7, 11, 0, 0, 0),
            (2012, 7, 15, 0, 0, 0),
            (2012, 7, 21, 0, 0, 0),
            (2012, 7, 22, 0, 0, 0),
            (2012, 7, 29, 0, 0, 0),
            (2012, 7, 31, 0, 0, 0),
        ],
        false,
    );
    // The same text under the Vixie rule is an AND: Sundays that are 1, 11,
    // 21 or 31. July 1st and then October 21st, 2012.
    series(
        r::Dialect::Vixie,
        "0 0 */10 * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 10, 21, 0, 0, 0)],
        false,
    );
    // `*/1` keeps the star bit: Sundays only.
    series(
        r::Dialect::Kubernetes,
        "0 0 */1 * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 8, 0, 0, 0),
            (2012, 7, 15, 0, 0, 0),
        ],
        false,
    );
    // `?` is `*`.
    series(
        r::Dialect::Kubernetes,
        "0 0 ? * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 7, 8, 0, 0, 0)],
        false,
    );
    // A full range without a star is restricted, so it ORs: every day.
    series(
        r::Dialect::Kubernetes,
        "0 0 1-31/1 * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 2, 0, 0, 0),
            (2012, 7, 3, 0, 0, 0),
        ],
        false,
    );
    // One starred item among others stars the field, with all days selected
    // by it: AND with Sundays.
    series(
        r::Dialect::Kubernetes,
        "0 0 *,5 * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 7, 8, 0, 0, 0)],
        false,
    );
    // `*/2,5` has no star item: OR.
    series(
        r::Dialect::Kubernetes,
        "0 0 */2,5 * Sun",
        (2012, 6, 30, 23, 59, 59),
        &[
            (2012, 7, 1, 0, 0, 0),
            (2012, 7, 3, 0, 0, 0),
            (2012, 7, 5, 0, 0, 0),
            (2012, 7, 7, 0, 0, 0),
            (2012, 7, 8, 0, 0, 0),
        ],
        false,
    );
    // Names, steps with a start, `a/n` as `a-max/n`, and plus signs.
    series(
        r::Dialect::Kubernetes,
        "0/15 +5 29 Feb ?",
        (2015, 12, 31, 23, 59, 59),
        &[
            (2016, 2, 29, 5, 0, 0),
            (2016, 2, 29, 5, 15, 0),
            (2016, 2, 29, 5, 30, 0),
            (2016, 2, 29, 5, 45, 0),
            (2020, 2, 29, 5, 0, 0),
        ],
        false,
    );
    // Sparse, found without robfig's five-year give-up.
    series(
        r::Dialect::Kubernetes,
        "0 0 29 2 ?",
        (2024, 3, 1, 0, 0, 0),
        &[(2028, 2, 29, 0, 0, 0), (2032, 2, 29, 0, 0, 0)],
        false,
    );
    // robfig gives up after five years; Occura finds 2104-02-29 (2100 is not
    // a leap year).
    series(
        r::Dialect::Kubernetes,
        "0 0 29 2 *",
        (2097, 3, 1, 0, 0, 0),
        &[(2104, 2, 29, 0, 0, 0), (2108, 2, 29, 0, 0, 0)],
        false,
    );
    // Never fires.
    series(
        r::Dialect::Kubernetes,
        "0 0 30 2 *",
        (2024, 3, 1, 0, 0, 0),
        &[],
        true,
    );
    series(
        r::Dialect::Vixie,
        "0 0 31 4 *",
        (2024, 3, 1, 0, 0, 0),
        &[],
        true,
    );
    // Month names, ranges with steps.
    series(
        r::Dialect::Kubernetes,
        "0 0 1 JAN-JUN/2 ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 3, 1, 0, 0, 0),
            (2024, 5, 1, 0, 0, 0),
            (2025, 1, 1, 0, 0, 0),
        ],
        false,
    );
    // Descriptors.
    series(
        r::Dialect::Kubernetes,
        "@weekly",
        (2012, 6, 30, 23, 59, 59),
        &[(2012, 7, 1, 0, 0, 0), (2012, 7, 8, 0, 0, 0)],
        false,
    );
    series(
        r::Dialect::Kubernetes,
        "@yearly",
        (2012, 6, 30, 23, 59, 59),
        &[(2013, 1, 1, 0, 0, 0), (2014, 1, 1, 0, 0, 0)],
        false,
    );
}

#[test]
fn quartz_vectors() {
    use r::Dialect::Quartz as Q;
    series(
        Q,
        "0 15 10 ? * MON-FRI",
        (2012, 6, 29, 11, 0, 0),
        &[
            (2012, 7, 2, 10, 15, 0),
            (2012, 7, 3, 10, 15, 0),
            (2012, 7, 4, 10, 15, 0),
            (2012, 7, 5, 10, 15, 0),
            (2012, 7, 6, 10, 15, 0),
            (2012, 7, 9, 10, 15, 0),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 L * ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 31, 0, 0, 0),
            (2024, 2, 29, 0, 0, 0),
            (2024, 3, 31, 0, 0, 0),
            (2024, 4, 30, 0, 0, 0),
            (2024, 5, 31, 0, 0, 0),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 L-2 * ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 29, 0, 0, 0),
            (2024, 2, 27, 0, 0, 0),
            (2024, 3, 29, 0, 0, 0),
            (2024, 4, 28, 0, 0, 0),
        ],
        false,
    );
    // LW: March 31st 2024 is a Sunday, June 30th too.
    series(
        Q,
        "0 0 0 LW * ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 31, 0, 0, 0),
            (2024, 2, 29, 0, 0, 0),
            (2024, 3, 29, 0, 0, 0),
            (2024, 4, 30, 0, 0, 0),
            (2024, 5, 31, 0, 0, 0),
            (2024, 6, 28, 0, 0, 0),
        ],
        false,
    );
    // 15W: June 15th 2024 is a Saturday, September 15th a Sunday.
    series(
        Q,
        "0 0 0 15W * ?",
        (2024, 5, 1, 0, 0, 0),
        &[
            (2024, 5, 15, 0, 0, 0),
            (2024, 6, 14, 0, 0, 0),
            (2024, 7, 15, 0, 0, 0),
            (2024, 8, 15, 0, 0, 0),
            (2024, 9, 16, 0, 0, 0),
        ],
        false,
    );
    // 1W never leaves the month: Saturday the 1st moves to Monday the 3rd.
    series(
        Q,
        "0 0 0 1W * ?",
        (2024, 4, 1, 0, 0, 0),
        &[
            (2024, 5, 1, 0, 0, 0),
            (2024, 6, 3, 0, 0, 0),
            (2024, 7, 1, 0, 0, 0),
            (2024, 8, 1, 0, 0, 0),
            (2024, 9, 2, 0, 0, 0),
        ],
        false,
    );
    // 28W in February: 2020-02-28 is a Friday, 2021-02-28 a Sunday that is the
    // last day, so Friday the 26th; 2015-02-28 was a Saturday.
    series(
        Q,
        "0 0 0 28W 2 ?",
        (2014, 12, 31, 0, 0, 0),
        &[
            (2015, 2, 27, 0, 0, 0),
            (2016, 2, 29, 0, 0, 0),
            (2017, 2, 28, 0, 0, 0),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 28W 2 ?",
        (2020, 1, 1, 0, 0, 0),
        &[
            (2020, 2, 28, 0, 0, 0),
            (2021, 2, 26, 0, 0, 0),
            (2022, 2, 28, 0, 0, 0),
            (2023, 2, 28, 0, 0, 0),
        ],
        false,
    );
    // Last Friday, third Friday, fifth Friday.
    series(
        Q,
        "0 0 0 ? * 6L",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 26, 0, 0, 0),
            (2024, 2, 23, 0, 0, 0),
            (2024, 3, 29, 0, 0, 0),
            (2024, 4, 26, 0, 0, 0),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 ? * 6#3",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 19, 0, 0, 0),
            (2024, 2, 16, 0, 0, 0),
            (2024, 3, 15, 0, 0, 0),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 ? * FRI#5",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 3, 29, 0, 0, 0),
            (2024, 5, 31, 0, 0, 0),
            (2024, 8, 30, 0, 0, 0),
            (2024, 11, 29, 0, 0, 0),
        ],
        false,
    );
    // Day of week `L` alone is Saturday.
    series(
        Q,
        "0 0 0 ? * L",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 6, 0, 0, 0),
            (2024, 1, 13, 0, 0, 0),
            (2024, 1, 20, 0, 0, 0),
        ],
        false,
    );
    // Wrapping weekday range FRI-MON is {6, 7, 1, 2}.
    series(
        Q,
        "0 0 0 ? * FRI-MON",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 5, 0, 0, 0),
            (2024, 1, 6, 0, 0, 0),
            (2024, 1, 7, 0, 0, 0),
            (2024, 1, 8, 0, 0, 0),
            (2024, 1, 12, 0, 0, 0),
        ],
        false,
    );
    // Wrapping hours, seconds, steps from a start, `*/n` from the minimum.
    series(
        Q,
        "0 0 22-2 * * ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 1, 1, 0, 0),
            (2024, 1, 1, 2, 0, 0),
            (2024, 1, 1, 22, 0, 0),
            (2024, 1, 1, 23, 0, 0),
            (2024, 1, 2, 0, 0, 0),
        ],
        false,
    );
    series(
        Q,
        "0/20 * * * * ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 1, 0, 0, 20),
            (2024, 1, 1, 0, 0, 40),
            (2024, 1, 1, 0, 1, 0),
            (2024, 1, 1, 0, 1, 20),
        ],
        false,
    );
    series(
        Q,
        "5/15 3 4 5 6 ?",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 6, 5, 4, 3, 5),
            (2024, 6, 5, 4, 3, 20),
            (2024, 6, 5, 4, 3, 35),
            (2024, 6, 5, 4, 3, 50),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 */2 * ?",
        (2024, 1, 28, 0, 0, 0),
        &[
            (2024, 1, 29, 0, 0, 0),
            (2024, 1, 31, 0, 0, 0),
            (2024, 2, 1, 0, 0, 0),
            (2024, 2, 3, 0, 0, 0),
        ],
        false,
    );
    series(
        Q,
        "0 0 0 ? * */2",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 2, 0, 0, 0),
            (2024, 1, 4, 0, 0, 0),
            (2024, 1, 6, 0, 0, 0),
            (2024, 1, 7, 0, 0, 0),
            (2024, 1, 9, 0, 0, 0),
        ],
        false,
    );
    // `*/0` is `*`, `a/0` is `a`.
    series(
        Q,
        "0 */0 5 * * ?",
        (2024, 1, 1, 0, 0, 0),
        &[(2024, 1, 1, 5, 0, 0), (2024, 1, 1, 5, 1, 0)],
        false,
    );
    series(
        Q,
        "0 7/0 5 * * ?",
        (2024, 1, 1, 0, 0, 0),
        &[(2024, 1, 1, 5, 7, 0), (2024, 1, 2, 5, 7, 0)],
        false,
    );
    // `7/6` in the month field is only July.
    series(
        Q,
        "0 0 0 1 7/6 ?",
        (2024, 1, 1, 0, 0, 0),
        &[(2024, 7, 1, 0, 0, 0), (2025, 7, 1, 0, 0, 0)],
        false,
    );
    series(
        Q,
        "0 0 0 1 1/6 ?",
        (2024, 1, 1, 0, 0, 0),
        &[(2024, 7, 1, 0, 0, 0), (2025, 1, 1, 0, 0, 0)],
        false,
    );
    // Year lists end the series.
    series(
        Q,
        "0 0 0 1 1 ? 2030-2032",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2030, 1, 1, 0, 0, 0),
            (2031, 1, 1, 0, 0, 0),
            (2032, 1, 1, 0, 0, 0),
        ],
        true,
    );
    // Wrapping day of month is modulo 31 regardless of the month's length.
    series(
        Q,
        "0 0 0 29-2 2 ?",
        (2023, 1, 1, 0, 0, 0),
        &[
            (2023, 2, 1, 0, 0, 0),
            (2023, 2, 2, 0, 0, 0),
            (2024, 2, 1, 0, 0, 0),
            (2024, 2, 2, 0, 0, 0),
            (2024, 2, 29, 0, 0, 0),
        ],
        false,
    );
    // Quartz test: the last day with an offset in a short month.
    series(
        Q,
        "0 0 12 L-3 FEB ?",
        (2023, 1, 1, 0, 0, 0),
        &[(2023, 2, 25, 12, 0, 0), (2024, 2, 26, 12, 0, 0)],
        false,
    );
    // Months by name, lower case.
    series(
        Q,
        "0 30 8 ? jun-aug mon",
        (2024, 5, 1, 0, 0, 0),
        &[(2024, 6, 3, 8, 30, 0), (2024, 6, 10, 8, 30, 0)],
        false,
    );
}

#[test]
fn eventbridge_vectors() {
    use r::Dialect::EventBridge as E;
    // `0/30 20-2 ? * MON-FRI *`: every 30 minutes from 20:00 to 02:59,
    // Monday to Friday by label date. 2024-01-01 is a Monday.
    series(
        E,
        "cron(0/30 20-2 ? * MON-FRI *)",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 1, 0, 30, 0),
            (2024, 1, 1, 1, 0, 0),
            (2024, 1, 1, 1, 30, 0),
            (2024, 1, 1, 2, 0, 0),
            (2024, 1, 1, 2, 30, 0),
            (2024, 1, 1, 20, 0, 0),
            (2024, 1, 1, 20, 30, 0),
            (2024, 1, 1, 21, 0, 0),
        ],
        false,
    );
    series(
        E,
        "cron(0/30 20-2 ? * MON-FRI *)",
        (2024, 1, 5, 22, 30, 0),
        &[
            (2024, 1, 5, 23, 0, 0),
            (2024, 1, 5, 23, 30, 0),
            // Saturday and Sunday are skipped by label date.
            (2024, 1, 8, 0, 0, 0),
        ],
        false,
    );
    // `15 10 ? * 6L 2019-2022`: the last Friday of each month.
    series(
        E,
        "cron(15 10 ? * 6L 2019-2022)",
        (2018, 12, 31, 0, 0, 0),
        &[
            (2019, 1, 25, 10, 15, 0),
            (2019, 2, 22, 10, 15, 0),
            (2019, 3, 29, 10, 15, 0),
        ],
        false,
    );
    series(
        E,
        "cron(15 10 ? * 6L 2019-2022)",
        (2022, 10, 1, 0, 0, 0),
        &[
            (2022, 10, 28, 10, 15, 0),
            (2022, 11, 25, 10, 15, 0),
            (2022, 12, 30, 10, 15, 0),
        ],
        true,
    );
    series(
        E,
        "cron(0 10 * * ? *)",
        (2024, 2, 28, 10, 0, 0),
        &[(2024, 2, 29, 10, 0, 0), (2024, 3, 1, 10, 0, 0)],
        false,
    );
    series(
        E,
        "cron(0 18 ? * MON-FRI *)",
        (2024, 1, 5, 18, 0, 0),
        &[(2024, 1, 8, 18, 0, 0), (2024, 1, 9, 18, 0, 0)],
        false,
    );
    series(
        E,
        "cron(0/5 8-17 ? * MON-FRI *)",
        (2024, 1, 1, 17, 55, 0),
        &[(2024, 1, 2, 8, 0, 0), (2024, 1, 2, 8, 5, 0)],
        false,
    );
    // `1/10` starts at the first minute: 1, 11, 21, 31, 41, 51.
    series(
        E,
        "cron(1/10 * * * ? *)",
        (2024, 1, 1, 0, 0, 0),
        &[
            (2024, 1, 1, 0, 1, 0),
            (2024, 1, 1, 0, 11, 0),
            (2024, 1, 1, 0, 21, 0),
            (2024, 1, 1, 0, 31, 0),
            (2024, 1, 1, 0, 41, 0),
            (2024, 1, 1, 0, 51, 0),
            (2024, 1, 1, 1, 1, 0),
        ],
        false,
    );
    // Years bound the set; the default is 1970-2199.
    series(
        E,
        "cron(0 0 1 1 ? 2198-2199)",
        (2197, 1, 1, 0, 0, 0),
        &[(2198, 1, 1, 0, 0, 0), (2199, 1, 1, 0, 0, 0)],
        true,
    );
    series(
        E,
        "cron(0 0 L * ? *)",
        (2024, 1, 1, 0, 0, 0),
        &[(2024, 1, 31, 0, 0, 0), (2024, 2, 29, 0, 0, 0)],
        false,
    );
    series(
        E,
        "cron(0 0 15W * ? *)",
        (2024, 5, 1, 0, 0, 0),
        &[
            (2024, 5, 15, 0, 0, 0),
            (2024, 6, 14, 0, 0, 0),
            (2024, 7, 15, 0, 0, 0),
        ],
        false,
    );
    // First Monday of the month; 2024-01-01 is itself a Monday.
    series(
        E,
        "cron(0 0 ? * 2#1 *)",
        (2024, 1, 1, 0, 0, 0),
        &[(2024, 2, 5, 0, 0, 0), (2024, 3, 4, 0, 0, 0)],
        false,
    );
}

#[test]
fn zoned_conformance() {
    use r::Dialect::*;
    let ny = "America/New_York";
    // robfig: the 1am nightly job runs twice on the fall-back day.
    zoned(
        Kubernetes,
        "30 1 * * *",
        ny,
        None,
        (2012, 11, 3, 0, 0, 0),
        (2012, 11, 6, 0, 0, 0),
        &[
            (2012, 11, 3, 5, 30, 0),
            (2012, 11, 4, 5, 30, 0),
            (2012, 11, 4, 6, 30, 0),
            (2012, 11, 5, 6, 30, 0),
        ],
    );
    // robfig: the 2am nightly job is skipped on the spring-forward day.
    zoned(
        Kubernetes,
        "0 2 * * *",
        ny,
        None,
        (2012, 3, 10, 0, 0, 0),
        (2012, 3, 13, 0, 0, 0),
        &[(2012, 3, 10, 7, 0, 0), (2012, 3, 12, 6, 0, 0)],
    );
    // robfig: Sao Paulo's midnight does not exist on 2018-11-04.
    zoned(
        Kubernetes,
        "0 0 * * *",
        "America/Sao_Paulo",
        None,
        (2018, 11, 2, 12, 0, 0),
        (2018, 11, 7, 0, 0, 0),
        &[
            (2018, 11, 3, 3, 0, 0),
            (2018, 11, 5, 2, 0, 0),
            (2018, 11, 6, 2, 0, 0),
        ],
    );
    // robfig: `30 2 11 3 ?` does not fire in New York in 2012.
    zoned(
        Kubernetes,
        "30 2 11 3 ?",
        ny,
        None,
        (2012, 3, 1, 0, 0, 0),
        (2013, 4, 1, 0, 0, 0),
        &[(2013, 3, 11, 6, 30, 0)],
    );
    // Quartz: a time in the gap never fires that day.
    zoned(
        Quartz,
        "0 30 2 * * ?",
        ny,
        None,
        (2025, 3, 8, 0, 0, 0),
        (2025, 3, 11, 12, 0, 0),
        &[
            (2025, 3, 8, 7, 30, 0),
            (2025, 3, 10, 6, 30, 0),
            (2025, 3, 11, 6, 30, 0),
        ],
    );
    // Quartz: a repeated time fires once, at the standard-time occurrence.
    zoned(
        Quartz,
        "0 30 1 * * ?",
        ny,
        None,
        (2025, 11, 1, 0, 0, 0),
        (2025, 11, 4, 0, 0, 0),
        &[
            (2025, 11, 1, 5, 30, 0),
            (2025, 11, 2, 6, 30, 0),
            (2025, 11, 3, 6, 30, 0),
        ],
    );
    // Quartz hourly: 01:00 EDT is not used, 01:00 EST is.
    zoned(
        Quartz,
        "0 0 * * * ?",
        ny,
        None,
        (2025, 11, 2, 3, 0, 0),
        (2025, 11, 2, 9, 0, 0),
        &[
            (2025, 11, 2, 3, 0, 0),
            (2025, 11, 2, 4, 0, 0),
            (2025, 11, 2, 6, 0, 0),
            (2025, 11, 2, 7, 0, 0),
            (2025, 11, 2, 8, 0, 0),
        ],
    );
    // Quartz: no phantom minutes across the spring gap.
    zoned(
        Quartz,
        "0 * * * * ?",
        ny,
        None,
        (2025, 3, 9, 6, 58, 0),
        (2025, 3, 9, 7, 2, 0),
        &[
            (2025, 3, 9, 6, 58, 0),
            (2025, 3, 9, 6, 59, 0),
            (2025, 3, 9, 7, 0, 0),
            (2025, 3, 9, 7, 1, 0),
        ],
    );
    // Vixie, fixed time: a skipped time runs at the transition; a repeated
    // time runs at its first pass.
    zoned(
        Vixie,
        "30 2 * * *",
        ny,
        None,
        (2025, 3, 8, 0, 0, 0),
        (2025, 3, 11, 0, 0, 0),
        &[
            (2025, 3, 8, 7, 30, 0),
            (2025, 3, 9, 7, 0, 0),
            (2025, 3, 10, 6, 30, 0),
        ],
    );
    zoned(
        Vixie,
        "0,30 1 * * *",
        ny,
        None,
        (2025, 11, 2, 0, 0, 0),
        (2025, 11, 3, 0, 0, 0),
        &[(2025, 11, 2, 5, 0, 0), (2025, 11, 2, 5, 30, 0)],
    );
    // Vixie, wildcard job: skipped times are skipped and repeated times run
    // in both passes.
    zoned(
        Vixie,
        "*/30 1 * * *",
        ny,
        None,
        (2025, 11, 2, 0, 0, 0),
        (2025, 11, 3, 0, 0, 0),
        &[
            (2025, 11, 2, 5, 0, 0),
            (2025, 11, 2, 5, 30, 0),
            (2025, 11, 2, 6, 0, 0),
            (2025, 11, 2, 6, 30, 0),
        ],
    );
    zoned(
        Vixie,
        "*/30 2 * * *",
        ny,
        None,
        (2025, 3, 9, 0, 0, 0),
        (2025, 3, 10, 0, 0, 0),
        &[],
    );
    zoned(
        Vixie,
        "0,30 2 * * *",
        ny,
        None,
        (2025, 3, 9, 0, 0, 0),
        (2025, 3, 10, 0, 0, 0),
        &[(2025, 3, 9, 7, 0, 0)],
    );
    // `@hourly` is a wildcard job.
    zoned(
        Vixie,
        "@hourly",
        ny,
        None,
        (2025, 11, 2, 4, 0, 0),
        (2025, 11, 2, 8, 0, 0),
        &[
            (2025, 11, 2, 4, 0, 0),
            (2025, 11, 2, 5, 0, 0),
            (2025, 11, 2, 6, 0, 0),
            (2025, 11, 2, 7, 0, 0),
        ],
    );
    // `@daily` is a fixed time: midnight in Sao Paulo runs at the transition.
    zoned(
        Vixie,
        "@daily",
        "America/Sao_Paulo",
        None,
        (2018, 11, 3, 12, 0, 0),
        (2018, 11, 5, 12, 0, 0),
        &[(2018, 11, 4, 3, 0, 0), (2018, 11, 5, 2, 0, 0)],
    );
    // Vixie, a thirty minute change at Lord Howe is under three hours.
    zoned(
        Vixie,
        "15 2 * * *",
        "Australia/Lord_Howe",
        None,
        (2012, 10, 5, 0, 0, 0),
        (2012, 10, 8, 0, 0, 0),
        &[
            (2012, 10, 5, 15, 45, 0),
            (2012, 10, 6, 15, 30, 0),
            (2012, 10, 7, 15, 15, 0),
        ],
    );
    zoned(
        Kubernetes,
        "15 2 * * *",
        "Australia/Lord_Howe",
        None,
        (2012, 10, 5, 0, 0, 0),
        (2012, 10, 8, 0, 0, 0),
        &[(2012, 10, 5, 15, 45, 0), (2012, 10, 7, 15, 15, 0)],
    );
    zoned(
        Posix,
        "15 2 * * *",
        "Australia/Lord_Howe",
        None,
        (2012, 10, 5, 0, 0, 0),
        (2012, 10, 8, 0, 0, 0),
        &[
            (2012, 10, 5, 15, 45, 0),
            (2012, 10, 6, 15, 45, 0),
            (2012, 10, 7, 15, 15, 0),
        ],
    );
    // Vixie, a 24 hour change at Apia is over three hours: skip.
    zoned(
        Vixie,
        "0 12 30 12 *",
        "Pacific/Apia",
        None,
        (2011, 12, 29, 0, 0, 0),
        (2012, 1, 1, 0, 0, 0),
        &[],
    );
    zoned(
        Posix,
        "0 12 30 12 *",
        "Pacific/Apia",
        None,
        (2011, 12, 29, 0, 0, 0),
        (2012, 1, 1, 0, 0, 0),
        &[(2011, 12, 30, 22, 0, 0)],
    );
    zoned(
        Kubernetes,
        "0 12 30 12 *",
        "Pacific/Apia",
        Some((Gap::ShiftBackward, Overlap::Both)),
        (2011, 12, 29, 0, 0, 0),
        (2012, 1, 1, 0, 0, 0),
        &[(2011, 12, 29, 22, 0, 0)],
    );
    zoned(
        Kubernetes,
        "0 12 30 12 *",
        "Pacific/Apia",
        Some((Gap::Transition, Overlap::Both)),
        (2011, 12, 29, 0, 0, 0),
        (2012, 1, 1, 0, 0, 0),
        &[(2011, 12, 30, 10, 0, 0)],
    );
    // London.
    zoned(
        Kubernetes,
        "30 1 * * *",
        "Europe/London",
        None,
        (2025, 3, 29, 0, 0, 0),
        (2025, 4, 1, 0, 0, 0),
        &[(2025, 3, 29, 1, 30, 0), (2025, 3, 31, 0, 30, 0)],
    );
    zoned(
        Kubernetes,
        "30 1 * * *",
        "Europe/London",
        None,
        (2025, 10, 25, 0, 0, 0),
        (2025, 10, 28, 0, 0, 0),
        &[
            (2025, 10, 25, 0, 30, 0),
            (2025, 10, 26, 0, 30, 0),
            (2025, 10, 26, 1, 30, 0),
            (2025, 10, 27, 1, 30, 0),
        ],
    );
    // EventBridge needs an explicit policy in a zone.
    zoned(
        EventBridge,
        "cron(30 2 * * ? *)",
        ny,
        SKIP_BOTH,
        (2025, 3, 8, 0, 0, 0),
        (2025, 3, 11, 12, 0, 0),
        &[
            (2025, 3, 8, 7, 30, 0),
            (2025, 3, 10, 6, 30, 0),
            (2025, 3, 11, 6, 30, 0),
        ],
    );
    zoned(
        EventBridge,
        "cron(30 1 * * ? *)",
        ny,
        Some((Gap::Skip, Overlap::Later)),
        (2025, 11, 1, 0, 0, 0),
        (2025, 11, 4, 0, 0, 0),
        &[
            (2025, 11, 1, 5, 30, 0),
            (2025, 11, 2, 6, 30, 0),
            (2025, 11, 3, 6, 30, 0),
        ],
    );
    // An explicit policy replaces a dialect's rule entirely.
    zoned(
        Quartz,
        "0 30 1 * * ?",
        ny,
        Some((Gap::Skip, Overlap::Earlier)),
        (2025, 11, 2, 0, 0, 0),
        (2025, 11, 3, 0, 0, 0),
        &[(2025, 11, 2, 5, 30, 0)],
    );
    zoned(
        Vixie,
        "30 1 * * *",
        ny,
        Some((Gap::Skip, Overlap::Both)),
        (2025, 11, 2, 0, 0, 0),
        (2025, 11, 3, 0, 0, 0),
        &[(2025, 11, 2, 5, 30, 0), (2025, 11, 2, 6, 30, 0)],
    );
    zoned(
        Kubernetes,
        "30 2 * * *",
        ny,
        Some((Gap::ShiftForward, Overlap::Both)),
        (2025, 3, 9, 0, 0, 0),
        (2025, 3, 10, 0, 0, 0),
        &[(2025, 3, 9, 7, 30, 0)],
    );
    zoned(
        Kubernetes,
        "30 2 * * *",
        ny,
        Some((Gap::ShiftBackward, Overlap::Both)),
        (2025, 3, 9, 0, 0, 0),
        (2025, 3, 10, 0, 0, 0),
        &[(2025, 3, 9, 6, 30, 0)],
    );
    // Labels that map to the same instant count once.
    zoned(
        Kubernetes,
        "0,30 2 9 3 *",
        ny,
        Some((Gap::Transition, Overlap::Both)),
        (2025, 3, 9, 0, 0, 0),
        (2025, 3, 10, 0, 0, 0),
        &[(2025, 3, 9, 7, 0, 0)],
    );
}

#[test]
fn eventbridge_zone_needs_policy() {
    let z = IanaZone::load("America/New_York").unwrap();
    let c = Cron::parse(OD::EventBridge, "cron(0 10 * * ? *)").unwrap();
    assert!(matches!(
        c.compile_in(z.as_zone(), None),
        Err(Error::Unsupported(_))
    ));
    assert!(c.compile().is_ok());
    assert!(c
        .compile_in(z.as_zone(), Some(occura::recurrence::LITERAL_CLOCK))
        .is_ok());
}

#[test]
fn source_is_kept_verbatim() {
    for (d, s) in [
        (r::Dialect::Vixie, "  @daily"),
        (r::Dialect::Quartz, "0 0 12\t* * ?  "),
        (r::Dialect::EventBridge, "cron(0 10 * * ? *)"),
        (r::Dialect::Kubernetes, "0\u{00A0}0 * * *"),
    ] {
        if let Ok(c) = Cron::parse(od(d), s) {
            assert_eq!(c.source(), s);
            assert_eq!(c.dialect(), od(d));
        }
    }
}

// ------------------------------------------------------------ model checks

/// The model against itself: sets, walks and brute force agree.
#[test]
fn reference_self_consistency() {
    use r::Dialect::*;
    let cases: &[(r::Dialect, &str)] = &[
        (Vixie, "*/17 3-5 */10 * Sun"),
        (Vixie, "0 0 1 6 5"),
        (Posix, "0 0 1 6 5"),
        (Posix, "0 0 * 6 5"),
        (Kubernetes, "*/17 3-5 */10 * Sun"),
        (Quartz, "15 30 4 ? * 6L"),
        (Quartz, "0 0 0 15W * ?"),
        (Quartz, "0 0 0 LW * ?"),
        (Quartz, "0 0 0 L-2 * ?"),
        (Quartz, "0 0 0 ? * 2#3"),
        (EventBridge, "cron(0/30 20-2 ? * MON-FRI *)"),
    ];
    for (d, e) in cases {
        let c = r::RefCron::parse(*d, e).unwrap();
        let lo = secs((2013, 1, 1, 0, 0, 0));
        let hi = secs((2014, 6, 1, 0, 0, 0));
        let labels = c.labels(lo, hi);
        let mut walked = Vec::new();
        let mut cur = r::label_to_ndt(lo - 1);
        while let Some(n) = c.next_local(cur, r::label_to_ndt(hi - 1)) {
            walked.push(r::ndt_to_label(n));
            cur = n;
        }
        assert_eq!(labels, walked, "{e}");
        let mut brute = Vec::new();
        let mut l = lo;
        while l < hi {
            let t = nd_tuple(r::label_to_ndt(l));
            if c.matches(t.0, t.1, t.2, t.3, t.4, t.5) {
                brute.push(l);
            }
            l += if c.secs.len() == 1 && c.secs.contains(&0) {
                60
            } else {
                1
            };
            if c.secs.len() != 1 || !c.secs.contains(&0) {
                // Non-minute rules: only check one month by seconds.
                if l > lo + 40 * 86400 {
                    break;
                }
            }
        }
        if c.secs.len() == 1 && c.secs.contains(&0) {
            assert_eq!(labels, brute, "{e}");
        } else {
            let cut = lo + 40 * 86400 + 1;
            let sub: Vec<i64> = labels.iter().copied().filter(|&x| x < cut).collect();
            assert_eq!(sub, brute, "{e}");
        }
    }
}

/// The zoned enumerator agrees with direct inversion of the wall clock.
#[test]
fn reference_zone_inversion() {
    let (lo, hi) = (secs((2025, 3, 8, 0, 0, 0)), secs((2025, 3, 11, 0, 0, 0)));
    let z = r::RefZone::load("America/New_York", lo, hi);
    for label in (lo..hi).step_by(60) {
        let wall = |u: i64| {
            u + if u < secs((2025, 3, 9, 7, 0, 0)) {
                -18000
            } else {
                -14400
            }
        };
        let hits: Vec<i64> = [label + 18000, label + 14400]
            .into_iter()
            .filter(|&u| wall(u) == label)
            .collect();
        match z.resolve(label) {
            r::Resolution::Unique(u) => assert_eq!(hits, vec![u]),
            r::Resolution::Gap { t, before, after } => {
                assert!(hits.is_empty());
                assert_eq!(
                    (t, before, after),
                    (secs((2025, 3, 9, 7, 0, 0)), -18000, -14400)
                );
            }
            _ => panic!("no overlap in March"),
        }
    }
}

// ---------------------------------------------- docs/cron.md, Previous occurrence

/// What Occura returned, in the terms of the model.
fn previous_of(got: Result<Next, Error>) -> r::RefPrevious {
    use r::{RefError, RefPrevious as P};
    match got {
        Ok(Next::At(i)) => P::At(i.unix_seconds()),
        Ok(Next::Exhausted) => P::Exhausted,
        Err(Error::OutOfRange) => P::OutOfRange,
        Err(Error::MissingTime) => P::Error(RefError::MissingTime),
        Err(Error::RepeatedTime) => P::Error(RefError::RepeatedTime),
        Err(Error::Unsupported(_)) => P::Error(RefError::Unsupported),
        other => panic!("{other:?}"),
    }
}

/// Successive predecessors of `before` in both engines. An error ends them.
fn previous(
    text: &str,
    zone: Option<&str>,
    pol: Option<(Gap, Overlap)>,
    before: T,
    expected: &[r::RefPrevious],
) {
    for d in [r::Dialect::Posix, r::Dialect::Vixie, r::Dialect::Kubernetes] {
        let rc = r::RefCron::parse(d, text).unwrap();
        let c = Cron::parse(od(d), text).unwrap();
        let plan = match zone {
            Some(z) => c.compile_in(IanaZone::load(z).unwrap().as_zone(), policy(pol)),
            None => c.compile(),
        };
        let plan = plan.unwrap();
        let mut cur = secs(before);
        for want in expected {
            let span = 9 * 366 * 86400;
            let model = match zone {
                Some(z) => {
                    let rz = r::RefZone::load(z, cur - span, cur);
                    rc.previous_zoned(&rz, rpolicy(pol), cur, span)
                }
                None => rc.previous_utc(cur, span),
            };
            assert_eq!(model, *want, "reference {d:?} {text:?} before {cur}");
            if !model_only() {
                let got = previous_of(plan.previous(inst(cur), WORK));
                assert_eq!(got, *want, "occura {d:?} {text:?} before {cur}");
            }
            if let r::RefPrevious::At(t) = want {
                cur = *t;
            }
        }
    }
}

/// The table of the section, and the days around both New York changes.
#[test]
fn previous_vectors() {
    use r::{RefError::*, RefPrevious::*};
    let at = |y, mo, d, h, mi| At(secs((y, mo, d, h, mi, 0)));
    let ny = Some("America/New_York");
    let gap = |g| Some((g, Overlap::Error));
    let overlap = |o| Some((Gap::Error, o));
    // 2025-01-06 is a Monday.
    let monday = (2025, 1, 6, 9, 30, 0);
    let friday = [at(2025, 1, 3, 9, 30), at(2025, 1, 2, 9, 30)];
    previous("30 9 * * 1-5", None, None, monday, &friday);
    // 2100 is not a leap year.
    let leap = [at(2096, 2, 29, 0, 0), at(2092, 2, 29, 0, 0)];
    previous("0 0 29 2 *", None, None, (2104, 2, 29, 0, 0, 0), &leap);
    let first = [at(1, 1, 1, 0, 0), Exhausted];
    previous("0 0 1 1 *", None, None, (1, 1, 1, 0, 0, 1), &first);

    // 02:30 is missing on 9 March. It was 07:30Z the day before.
    let spring = (2025, 3, 9, 12, 0, 0);
    let eve = at(2025, 3, 8, 7, 30);
    let missing = Error(MissingTime);
    previous("30 2 * * *", ny, gap(Gap::Skip), spring, &[eve]);
    for (g, minute) in [
        (Gap::ShiftForward, at(2025, 3, 9, 7, 30)),
        (Gap::ShiftBackward, at(2025, 3, 9, 6, 30)),
        (Gap::Transition, at(2025, 3, 9, 7, 0)),
    ] {
        previous("30 2 * * *", ny, gap(g), spring, &[minute, eve]);
    }
    previous("30 2 * * *", ny, gap(Gap::Error), spring, &[missing]);
    let e = (2025, 3, 9, 6, 30, 0);
    previous("30 2 * * *", ny, gap(Gap::Error), e, &[eve]);
    // 03:30 EDT is l of the missing 02:30.
    let after = (2025, 3, 9, 7, 30, 1);
    let both = [at(2025, 3, 9, 7, 30), missing];
    previous("30 2,3 * * *", ny, gap(Gap::Error), after, &both);
    // 03:00 EDT follows 01:30 EST, and 03:30 EDT is the shifted 02:30 too.
    let half_hours = [
        at(2025, 3, 9, 8, 0),
        at(2025, 3, 9, 7, 30),
        at(2025, 3, 9, 7, 0),
        at(2025, 3, 9, 6, 30),
    ];
    for g in [Gap::Skip, Gap::ShiftForward] {
        let before = (2025, 3, 9, 8, 30, 0);
        previous("0,30 * * * *", ny, gap(g), before, &half_hours);
    }

    // 01:30 repeats on 2 November, at 05:30Z and 06:30Z.
    let autumn = (2025, 11, 2, 12, 0, 0);
    let (early, late) = (at(2025, 11, 2, 5, 30), at(2025, 11, 2, 6, 30));
    let eve = at(2025, 11, 1, 5, 30);
    for (o, want) in [
        (Overlap::Both, vec![late, early, eve]),
        (Overlap::Earlier, vec![early, eve]),
        (Overlap::Later, vec![late, eve]),
        (Overlap::Skip, vec![eve]),
        (Overlap::Error, vec![Error(RepeatedTime)]),
    ] {
        previous("30 1 * * *", ny, overlap(o), autumn, &want);
    }

    // +10:30 at 02:00 becomes +11 at 02:30. The label 02:15 lands on 02:45.
    let instants = [
        at(2025, 10, 4, 15, 45),
        at(2025, 10, 4, 15, 30),
        at(2025, 10, 3, 16, 0),
        at(2025, 10, 3, 15, 45),
    ];
    let (island, forward) = (Some("Australia/Lord_Howe"), gap(Gap::ShiftForward));
    let before = (2025, 10, 4, 16, 0, 0);
    previous("15,30 2 * * *", island, forward, before, &instants);
}

/// One caller table for the model and for Occura.
fn table(first: i64, changes: &[(i64, i64)]) -> (r::RefZone, Zone) {
    let (mut start, mut off, mut segs) = (i64::MIN / 4, first, Vec::new());
    for &(end, next) in changes {
        segs.push(r::Seg { start, end, off });
        (start, off) = (end, next);
    }
    let end = i64::MAX / 4;
    segs.push(r::Seg { start, end, off });
    let name = "Table".to_string();
    let transitions: Vec<_> = changes
        .iter()
        .map(|&(at, offset)| Transition {
            at: inst(at),
            offset: offset as i32,
        })
        .collect();
    let zone = Zone::new(&name, "1", first as i32, &transitions).unwrap();
    (r::RefZone { name, segs }, zone)
}

/// "Errors": a rejected label fails the query only if l > r. The spring change
/// of New York, after an offset ten hours west that widens the search down to
/// the missing 02:30, whose l is 07:30Z. That is also 03:30 EDT.
#[test]
fn previous_with_l_equal_to_r() {
    use r::{RefError::MissingTime, RefPrevious::*};
    let february = secs((2025, 2, 1, 0, 0, 0));
    let march = secs((2025, 3, 9, 7, 0, 0));
    let (model, zone) = table(-36_000, &[(february, -18_000), (march, -14_400)]);
    let reject = Some((Gap::Error, Overlap::Error));
    let half_past = secs((2025, 3, 9, 7, 30, 0));
    for (t, want) in [
        (half_past, Error(MissingTime)),
        (half_past + 1, At(half_past)),
    ] {
        let (d, text) = (r::Dialect::Posix, "30 2,3 * * *");
        let rc = r::RefCron::parse(d, text).unwrap();
        let got = rc.previous_zoned(&model, rpolicy(reject), t, 40 * 86400);
        assert_eq!(got, want, "reference before {t}");
        if !model_only() {
            let plan = Cron::parse(od(d), text).unwrap();
            let plan = plan.compile_in(zone.clone(), policy(reject)).unwrap();
            let got = previous_of(plan.previous(inst(t), WORK));
            assert_eq!(got, want, "occura before {t}");
        }
    }
}

/// The Temporal dialect conjoins the day fields and is not in this model.
/// 13 June 2025 and 13 December 2024 are the Fridays the 13th before 2026.
#[test]
fn previous_friday_the_13th() {
    let plan = Cron::parse(OD::Temporal, "0 0 13 * fri").unwrap();
    let plan = plan.compile().unwrap();
    let mut cur = inst(secs((2026, 1, 1, 0, 0, 0)));
    for day in [(2025, 6), (2024, 12), (2024, 9)] {
        let want = inst(secs((day.0, day.1, 13, 0, 0, 0)));
        assert_eq!(plan.previous(cur, WORK), Ok(Next::At(want)));
        cur = want;
    }
}

// -------------------------------------------------------------- properties

mod props {
    use super::*;
    use proptest::prelude::*;

    fn config(default_cases: u32) -> ProptestConfig {
        kit::config(default_cases, 0x0CC0_2026_1218)
    }

    // ---------------------------------------------------------- generators

    #[derive(Clone, Copy)]
    pub struct Spec {
        lo: u32,
        hi: u32,
        names: &'static [&'static str],
        /// Value of names[0].
        base: u32,
    }
    const MONTHS: &[&str] = &[
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    const DAYS: &[&str] = &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    const NONE: &[&str] = &[];

    const GARBAGE: &[&str] = &[
        "L", "W", "?", "#", "$", "~", "**", "/2", "1//2", "5/0", "*/", "-", "1-", "-1", "FOO",
        "MONDAY", "MO", "1;2", "*5", "*-5", "@daily", "L-3", "LW", "15W", "6L", "6#2", "1#", "0x5",
        "+5", "--", "a", "99", "100", "0", "00", "*/0", "*/99", "1-99", "99-1", "5-1", "1/0",
        "2200", "1969", "\u{ff11}", "1,", ",", "*,", "jan", "Mon", "SUNDAY", "L-30", "L-28", "29W",
        "31W", "6L,2", "3#1,6#3", "10-12W", "1W,15W", "*/1", "?/2", "5/15",
    ];

    fn zero_pad(v: u32, pad: bool) -> String {
        if pad {
            format!("0{v}")
        } else {
            v.to_string()
        }
    }

    /// A value token: number (maybe zero padded) or a name.
    fn atom(s: Spec, name_ok: bool, upper_only: bool) -> BoxedStrategy<String> {
        (s.lo..=s.hi, 0u8..8, any::<bool>())
            .prop_map(move |(v, kind, flag)| {
                let idx = v.wrapping_sub(s.base) as usize;
                if name_ok && idx < s.names.len() && kind < 3 {
                    let n = s.names[idx];
                    if upper_only || kind == 0 {
                        n.to_string()
                    } else if kind == 1 {
                        n.to_ascii_lowercase()
                    } else {
                        let mut c = n.chars();
                        let f = c.next().unwrap();
                        format!("{f}{}", c.as_str().to_ascii_lowercase())
                    }
                } else {
                    zero_pad(v, flag && v < 10 && kind == 7 && !upper_only)
                }
            })
            .boxed()
    }

    #[derive(Clone, Copy)]
    pub struct Opts {
        /// Only well-formed, in-range, ordered items.
        strict: bool,
        names: bool,
        upper_only: bool,
        star_step_max: u32,
        single_step_max: u32,
        range_step: bool,
        /// Reversed ranges allowed in strict mode (wrapping dialects).
        wrap: bool,
        plus: bool,
        empty_items: bool,
        /// A step on a range must not exceed `b - lo` (Vixie).
        step_by_end: bool,
    }

    fn item(s: Spec, o: Opts) -> BoxedStrategy<String> {
        let a = atom(s, o.names, o.upper_only);
        let nums = (s.lo..=s.hi).boxed();
        let mut parts: Vec<(u32, BoxedStrategy<String>)> =
            vec![(8, Just("*".to_string()).boxed()), (22, a.clone())];
        if o.star_step_max > 0 {
            let top = if o.strict {
                o.star_step_max
            } else {
                o.star_step_max + 3
            };
            parts.push((8, (1..=top).prop_map(|n| format!("*/{n}")).boxed()));
        }
        if o.single_step_max > 0 {
            let top = if o.strict {
                o.single_step_max
            } else {
                o.single_step_max + 3
            };
            parts.push((
                6,
                (a.clone(), 1..=top)
                    .prop_map(|(a, n)| format!("{a}/{n}"))
                    .boxed(),
            ));
        }
        // Ranges: values chosen then printed as atoms.
        let range = (
            nums.clone(),
            nums.clone(),
            1u32..=12,
            any::<bool>(),
            any::<bool>(),
        )
            .prop_map(move |(x, y, n, step, use_name)| {
                let (mut a, mut b) = (x, y);
                if o.strict && !o.wrap && a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                let show = |v: u32| -> String {
                    let idx = v.wrapping_sub(s.base) as usize;
                    if o.names && use_name && idx < s.names.len() {
                        s.names[idx].to_string()
                    } else {
                        v.to_string()
                    }
                };
                if step && o.range_step && a != b {
                    let mut n = n;
                    if o.step_by_end && a < b {
                        n = n.min((b - s.lo).max(1));
                    }
                    if a > b {
                        // Wrapping ranges take no step in any dialect.
                        return format!("{}-{}", show(a), show(b));
                    }
                    format!("{}-{}/{n}", show(a), show(b))
                } else {
                    format!("{}-{}", show(a), show(b))
                }
            })
            .boxed();
        parts.push((16, range));
        if !o.strict {
            parts.push((
                5,
                prop::sample::select(GARBAGE.to_vec())
                    .prop_map(|s| s.to_string())
                    .boxed(),
            ));
            parts.push((
                3,
                prop_oneof![
                    (s.hi + 1..s.hi + 40).prop_map(|v| v.to_string()),
                    Just(s.lo.saturating_sub(1).to_string()),
                ]
                .boxed(),
            ));
        }
        if o.plus {
            parts.push((
                4,
                a.prop_map(|a| {
                    if a.chars().all(|c| c.is_ascii_digit()) {
                        format!("+{a}")
                    } else {
                        a
                    }
                })
                .boxed(),
            ));
        }
        if o.empty_items {
            parts.push((2, Just(String::new()).boxed()));
        }
        proptest::strategy::Union::new_weighted(parts).boxed()
    }

    fn field(s: Spec, o: Opts) -> BoxedStrategy<String> {
        prop::collection::vec(item(s, o), 1..=3)
            .prop_map(|v| v.join(","))
            .boxed()
    }

    const MIN: Spec = Spec {
        lo: 0,
        hi: 59,
        names: NONE,
        base: 0,
    };
    const HOUR: Spec = Spec {
        lo: 0,
        hi: 23,
        names: NONE,
        base: 0,
    };
    const DOM: Spec = Spec {
        lo: 1,
        hi: 31,
        names: NONE,
        base: 0,
    };
    const MONTH: Spec = Spec {
        lo: 1,
        hi: 12,
        names: MONTHS,
        base: 1,
    };
    const DOW0: Spec = Spec {
        lo: 0,
        hi: 6,
        names: DAYS,
        base: 0,
    };
    const DOW7: Spec = Spec {
        lo: 0,
        hi: 7,
        names: DAYS,
        base: 0,
    };
    const DOW1: Spec = Spec {
        lo: 1,
        hi: 7,
        names: DAYS,
        base: 1,
    };
    const YEAR: Spec = Spec {
        lo: 1970,
        hi: 2199,
        names: NONE,
        base: 0,
    };

    fn base_opts(strict: bool) -> Opts {
        Opts {
            strict,
            names: false,
            upper_only: false,
            star_step_max: 0,
            single_step_max: 0,
            range_step: false,
            wrap: false,
            plus: false,
            empty_items: false,
            step_by_end: false,
        }
    }

    /// Prefer small hours and minutes so labels land near transitions.
    fn hour_field(s: Spec, o: Opts, steps: bool) -> BoxedStrategy<String> {
        let mut lits = vec![
            "0", "1", "2", "3", "1-3", "0-2", "2-3", "*", "0,1,2", "1,2", "0-5",
        ];
        if steps {
            lits.extend(["*/2", "0-5/2"]);
        }
        prop_oneof![
            3 => field(s, o),
            2 => prop::sample::select(lits).prop_map(String::from),
        ]
        .boxed()
    }
    fn min_field(s: Spec, o: Opts, steps: bool) -> BoxedStrategy<String> {
        let mut lits = vec!["0", "30", "0,30", "15", "*", "45", "10,50", "0-30"];
        if steps {
            lits.extend(["*/15", "0-59/20", "*/30"]);
        }
        prop_oneof![
            3 => field(s, o),
            2 => prop::sample::select(lits).prop_map(String::from),
        ]
        .boxed()
    }

    fn five(d: r::Dialect, strict: bool) -> BoxedStrategy<String> {
        let mut o = base_opts(strict);
        let dow = match d {
            r::Dialect::Posix => Spec {
                lo: 0,
                hi: 6,
                names: NONE,
                base: 0,
            },
            r::Dialect::Vixie => {
                o.names = true;
                o.star_step_max = 7;
                o.range_step = true;
                o.step_by_end = true;
                DOW7
            }
            _ => {
                o.names = true;
                o.star_step_max = 7;
                o.single_step_max = 7;
                o.range_step = true;
                o.plus = d == r::Dialect::Kubernetes;
                o.empty_items = d == r::Dialect::Kubernetes;
                DOW0
            }
        };
        let no_names = Opts { names: false, ..o };
        let month = Spec {
            names: if o.names { MONTHS } else { NONE },
            ..MONTH
        };
        let dow = Spec {
            names: if o.names { DAYS } else { NONE },
            ..dow
        };
        (
            min_field(MIN, no_names, o.star_step_max > 0),
            hour_field(HOUR, no_names, o.star_step_max > 0),
            field(DOM, no_names),
            field(month, o),
            field(dow, o),
            0u8..40,
            prop::sample::select(vec![
                "@yearly",
                "@annually",
                "@monthly",
                "@weekly",
                "@daily",
                "@midnight",
                "@hourly",
                "@reboot",
                "@every 1h",
                "@Daily",
                "@",
            ]),
        )
            .prop_map(move |(a, b, c, m, w, shape, mac)| {
                if !strict && shape == 0 {
                    return mac.to_string();
                }
                if !strict && shape == 1 {
                    return format!("{a} {b} {c} {m}");
                }
                if !strict && shape == 2 {
                    return format!("{a} {b} {c} {m} {w} {a}");
                }
                if !strict && shape == 3 {
                    return format!(" \t{a}  {b}\t{c} {m} {w} ");
                }
                format!("{a} {b} {c} {m} {w}")
            })
            .boxed()
    }

    /// Day-of-month and day-of-week arrangement for Quartz and EventBridge.
    fn quartz_days(eb: bool, strict: bool) -> BoxedStrategy<(String, String)> {
        let mut o = base_opts(strict);
        o.names = true;
        o.upper_only = eb;
        o.star_step_max = 7;
        o.single_step_max = 7;
        o.range_step = true;
        o.wrap = !eb;
        let dom_spec = DOM;
        let dow_o = Opts {
            star_step_max: if eb { 0 } else { 7 },
            single_step_max: if eb { 0 } else { 7 },
            range_step: !eb,
            names: true,
            ..o
        };
        let dom_o = Opts {
            names: false,
            upper_only: false,
            ..o
        };
        let mut dom_parts: Vec<(u32, BoxedStrategy<String>)> = vec![
            (6, field(dom_spec, dom_o)),
            (1, Just("L".to_string()).boxed()),
            (1, (1u32..=28).prop_map(|n| format!("{n}W")).boxed()),
        ];
        if !eb {
            dom_parts.push((1, (1u32..=27).prop_map(|n| format!("L-{n}")).boxed()));
            dom_parts.push((1, Just("LW".to_string()).boxed()));
        }
        let dom_items = proptest::strategy::Union::new_weighted(dom_parts);
        let dow_items = prop_oneof![
            6 => field(DOW1, dow_o),
            1 => Just("L".to_string()),
            1 => (1u32..=7).prop_map(|n| format!("{n}L")),
            1 => prop::sample::select(DAYS.to_vec()).prop_map(|d| format!("{d}L")),
            1 => (1u32..=7, 1u32..=5).prop_map(|(n, k)| format!("{n}#{k}")),
            1 => (prop::sample::select(DAYS.to_vec()), 1u32..=5).prop_map(|(d, k)| format!("{d}#{k}")),
        ];
        let loose_dom = if strict {
            Just(String::new()).boxed()
        } else {
            prop::sample::select(vec![
                "L-28", "29W", "L,15", "15W,20W", "L-3W", "0W", "L-0", "32W", "?,1",
            ])
            .prop_map(String::from)
            .boxed()
        };
        let loose_dow = if strict {
            Just(String::new()).boxed()
        } else {
            prop::sample::select(vec![
                "L,6", "3#1,6#3", "6L#2", "L#2", "0L", "6#6", "6#0", "8L", "FRIL#1",
            ])
            .prop_map(String::from)
            .boxed()
        };
        (dom_items, dow_items, 0u8..12, loose_dom, loose_dow)
            .prop_map(move |(dom, dow, arr, ld, lw)| {
                if strict {
                    if arr % 2 == 0 {
                        ("?".to_string(), dow)
                    } else {
                        (dom, "?".to_string())
                    }
                } else {
                    match arr {
                        0 => ("?".into(), "?".into()),
                        1 => (dom, dow),
                        2 => ("?".into(), lw),
                        3 => (ld, "?".into()),
                        4..=6 => ("?".into(), dow),
                        _ => (dom, "?".into()),
                    }
                }
            })
            .boxed()
    }

    fn quartz(strict: bool) -> BoxedStrategy<String> {
        let o = Opts {
            names: false,
            star_step_max: 23,
            single_step_max: 23,
            range_step: true,
            wrap: true,
            ..base_opts(strict)
        };
        let sec_min = Opts {
            star_step_max: 59,
            single_step_max: 59,
            ..o
        };
        let hour_o = Opts {
            star_step_max: 23,
            single_step_max: 23,
            ..o
        };
        let month_o = Opts {
            names: true,
            star_step_max: 12,
            single_step_max: 12,
            ..o
        };
        let year_o = Opts {
            wrap: false,
            star_step_max: 9,
            single_step_max: 9,
            ..o
        };
        (
            field(MIN, sec_min),
            min_field(MIN, sec_min, true),
            hour_field(HOUR, hour_o, true),
            quartz_days(false, strict),
            field(MONTH, month_o),
            prop::option::of(field(YEAR, year_o)),
            0u8..30,
        )
            .prop_map(move |(s, m, h, (dom, dow), mo, y, shape)| {
                let mut v = vec![s, m, h, dom, mo, dow];
                if let Some(y) = y {
                    v.push(y);
                }
                if !strict {
                    match shape {
                        0 => {
                            v.pop();
                        }
                        1 => v.push("2030".into()),
                        2 => v.push("*".into()),
                        _ => {}
                    }
                }
                v.join(" ")
            })
            .boxed()
    }

    fn eventbridge(strict: bool) -> BoxedStrategy<String> {
        let o = Opts {
            names: false,
            star_step_max: 23,
            single_step_max: 23,
            range_step: true,
            wrap: false,
            upper_only: true,
            ..base_opts(strict)
        };
        let min_o = Opts {
            star_step_max: 59,
            single_step_max: 59,
            ..o
        };
        let hour_o = Opts {
            star_step_max: 23,
            single_step_max: 23,
            wrap: true,
            range_step: false,
            ..o
        };
        let month_o = Opts {
            names: true,
            star_step_max: 12,
            single_step_max: 12,
            ..o
        };
        let year_o = Opts {
            star_step_max: 9,
            single_step_max: 9,
            ..o
        };
        (
            min_field(MIN, min_o, true),
            hour_field(HOUR, hour_o, true),
            quartz_days(true, strict),
            field(MONTH, month_o),
            prop_oneof![3 => field(YEAR, year_o), 2 => Just("*".to_string())],
            0u8..30,
            any::<bool>(),
        )
            .prop_map(move |(m, h, (dom, dow), mo, y, shape, wrap)| {
                let mut v = vec![m, h, dom, mo, dow, y];
                if !strict {
                    match shape {
                        0 => {
                            v.pop();
                        }
                        1 => v.push("*".into()),
                        _ => {}
                    }
                }
                let body = v.join(" ");
                if wrap || shape == 2 {
                    format!("cron({body})")
                } else {
                    body
                }
            })
            .boxed()
    }

    /// The text between `,`, `/` and `-` in a Quartz or EventBridge item:
    /// valid values, special tokens, near misses of both, `*` beside other
    /// text and text around `#`.
    fn operand(s: Spec, eb: bool) -> BoxedStrategy<String> {
        const TOKENS: &[&str] = &[
            "L", "W", "LW", "WL", "WW", "LL", "XL", "HW", "aW", "LON", "CAL", "L1", "L0", "0LL",
            "1LW", "7JUL", "3THU", "W6", "JANL", "JULL", "MONL", "MONW", "MONDAY", "MONDAYL",
            "JANUARY", "A", "FOO",
        ];
        const HASHES: &[&str] = &[
            "#",
            "##",
            "#0",
            "#99",
            "2#",
            "2#2",
            "2#6",
            "2#99",
            "99#2",
            "L#",
            "W#0",
            "WL#",
            "A#2",
            "XL#2",
            "W6#3",
            "3THU#3",
            "6L#2",
            "2#L",
            "2#2#2",
            "MON#2",
            "MON#0",
            "MONDAY#2",
            "MONDAY#6",
            "MONDAYL#0",
            "*#2",
            "#*",
            "?#",
        ];
        const STARS: &[&str] = &[
            "*", "*", "**", "*L", "*XL", "L*", "W*", "2*", "*2", "?", "*?",
        ];
        let list = |l: &'static [&'static str]| prop::sample::select(l).prop_map(String::from);
        prop_oneof![
            6 => atom(s, true, eb),
            2 => (0..=s.hi + 40).prop_map(|v| v.to_string()),
            1 => (0..=s.hi + 2, prop::sample::select(vec!["L", "W"]))
                .prop_map(|(v, l)| format!("{v}{l}")),
            6 => list(TOKENS),
            4 => list(HASHES),
            1 => (0u32..=9, 0u32..=9).prop_map(|(n, k)| format!("{n}#{k}")),
            2 => list(STARS),
            1 => Just(String::new()),
        ]
        .boxed()
    }

    /// Up to three range ends and up to two steps, each any operand.
    fn odd_item(s: Spec, eb: bool) -> BoxedStrategy<String> {
        let part = || {
            prop_oneof![
                5 => prop::collection::vec(operand(s, eb), 1),
                3 => prop::collection::vec(operand(s, eb), 2),
                1 => prop::collection::vec(operand(s, eb), 3),
            ]
            .prop_map(|ends| ends.join("-"))
        };
        let step = prop_oneof![
            2 => (0u32..=70).prop_map(|n| n.to_string()),
            5 => operand(s, eb),
            1 => part(),
        ];
        (
            prop_oneof![1 => Just("*".to_string()), 5 => part()],
            prop_oneof![
                4 => Just(0usize),
                5 => Just(1),
                1 => Just(2),
            ]
            .prop_flat_map(move |n| prop::collection::vec(step.clone(), n)),
        )
            .prop_map(|(range, steps)| {
                steps
                    .iter()
                    .fold(range, |item, step| format!("{item}/{step}"))
            })
            .boxed()
    }

    /// A valid expression in which one field holds an odd item, so that no
    /// other field decides the class.
    fn odd(eb: bool) -> BoxedStrategy<String> {
        let specs = [MIN, MIN, HOUR, DOM, MONTH, DOW1, YEAR];
        (usize::from(eb)..specs.len())
            .prop_flat_map(move |at| {
                let s = specs[at];
                (
                    Just(at),
                    odd_item(s, eb),
                    prop::option::weighted(0.2, (atom(s, true, eb), any::<bool>())),
                )
            })
            .prop_map(move |(at, item, beside)| {
                let text = match beside {
                    Some((other, true)) => format!("{other},{item}"),
                    Some((other, false)) => format!("{item},{other}"),
                    None => item,
                };
                let mut v = ["0", "0", "0", "?", "*", "*", "*"].map(String::from);
                if at == 3 {
                    v[5] = "?".into();
                }
                v[at] = text;
                v[usize::from(eb)..].join(" ")
            })
            .boxed()
    }

    pub fn expr(d: r::Dialect, strict: bool) -> BoxedStrategy<String> {
        let eb = d == r::Dialect::EventBridge;
        if !strict && (eb || d == r::Dialect::Quartz) {
            let whole = if eb {
                eventbridge(false)
            } else {
                quartz(false)
            };
            return prop_oneof![whole, odd(eb)].boxed();
        }
        match d {
            r::Dialect::Quartz => quartz(strict),
            r::Dialect::EventBridge => eventbridge(strict),
            _ => five(d, strict),
        }
    }

    /// Mostly accepted expressions, some arbitrary input.
    pub fn any_expr(d: r::Dialect) -> BoxedStrategy<String> {
        prop_oneof![7 => expr(d, true), 3 => expr(d, false)].boxed()
    }

    fn dialect() -> impl Strategy<Value = r::Dialect> {
        prop::sample::select(r::ALL_DIALECTS.to_vec())
    }

    /// One odd item in an otherwise valid Quartz or EventBridge input.
    fn dt_odd() -> BoxedStrategy<(r::Dialect, String)> {
        prop_oneof![
            odd(false).prop_map(|t| (r::Dialect::Quartz, t)),
            odd(true).prop_map(|t| (r::Dialect::EventBridge, t)),
        ]
        .boxed()
    }

    fn dt_any() -> BoxedStrategy<(r::Dialect, String)> {
        dialect()
            .prop_flat_map(|d| any_expr(d).prop_map(move |t| (d, t)))
            .boxed()
    }
    fn dt_strict() -> BoxedStrategy<(r::Dialect, String)> {
        dialect()
            .prop_flat_map(|d| expr(d, true).prop_map(move |t| (d, t)))
            .boxed()
    }

    fn label() -> impl Strategy<Value = T> {
        (
            1971i32..=2185,
            1u32..=12,
            1u32..=28,
            0u32..24,
            0u32..60,
            0u32..60,
        )
    }

    fn zone_case() -> impl Strategy<Value = (&'static str, i32, usize)> {
        (
            prop::sample::select(vec![
                ("America/New_York", 2012),
                ("America/New_York", 2025),
                ("Europe/London", 2025),
                ("Australia/Lord_Howe", 2012),
                ("Australia/Lord_Howe", 2025),
                ("Pacific/Apia", 2011),
                ("America/Sao_Paulo", 2018),
            ]),
            0usize..6,
        )
            .prop_map(|((z, y), i)| (z, y, i))
    }

    fn any_policy() -> impl Strategy<Value = (Gap, Overlap)> {
        (
            prop::sample::select(vec![
                Gap::Skip,
                Gap::ShiftForward,
                Gap::ShiftBackward,
                Gap::Transition,
            ]),
            prop::sample::select(vec![
                Overlap::Earlier,
                Overlap::Later,
                Overlap::Both,
                Overlap::Skip,
            ]),
        )
    }

    // ----------------------------------------------------------- checks

    fn policy_with_errors() -> impl Strategy<Value = (Gap, Overlap)> {
        (any_policy(), 0u8..4).prop_map(|((g, o), errors)| {
            (
                if errors & 1 == 0 { g } else { Gap::Error },
                if errors & 2 == 0 { o } else { Overlap::Error },
            )
        })
    }

    /// Offsets up to a day from UTC and changes at least two days apart, the
    /// closest that a caller table allows. Exact hours meet the Vixie limit.
    fn any_table() -> impl Strategy<Value = (i64, Vec<(i64, i64)>)> {
        let offset = prop_oneof![
            (-23i64..=23).prop_map(|h| h * 3600),
            (-95i64..=95).prop_map(|q| q * 900),
            -86_399i64..=86_399,
        ];
        let step = prop_oneof![Just(0i64), 0i64..200_000];
        let change = (step, offset.clone());
        (offset, prop::collection::vec(change, 1..4)).prop_map(|(first, changes)| {
            let mut at = secs((2025, 3, 7, 0, 0, 0));
            let changes = changes.into_iter().map(|(step, offset)| {
                at += 2 * 86400 + step;
                (at, offset)
            });
            (first, changes.collect())
        })
    }

    /// Compare `previous` with the model, and with `next` and `between`.
    fn check_previous(
        rc: &r::RefCron,
        plan: &occura::recurrence::cron::CronPlan,
        want: r::RefPrevious,
        (t, span): (i64, i64),
        what: &str,
    ) {
        use r::RefPrevious as P;
        let got = previous_of(plan.previous(inst(t), WORK));
        match (want, got) {
            // The model did not look further back.
            (P::NothingInSpan, P::At(p)) => assert!(p < t - span, "{what}: extra {p}"),
            (P::NothingInSpan, _) => {}
            _ => assert_eq!(got, want, "{what}"),
        }
        let P::At(p) = got else { return };
        // Round trips. `next` and `matches` can fail where `previous` does not.
        if let (Ok(member), Ok(next), Ok(back)) = (
            plan.matches(inst(t), WORK),
            plan.next(inst(t), WORK),
            plan.next(inst(p), WORK),
        ) {
            let here = Next::At(inst(t));
            let expected = if member { &here } else { &next };
            assert_eq!(&back, expected, "{what}: next(previous)");
            if let Next::At(n) = next {
                let expected = if member { t } else { p };
                if let Ok(q) = plan.previous(n, WORK) {
                    assert_eq!(q, Next::At(inst(expected)), "{what}: previous(next)");
                }
            }
        }
        // The last item of a wide enough window.
        let lo = p - if rc.time_count() > 2000 { 600 } else { 86_400 };
        let Ok(page) = plan.between(inst(lo)..inst(t), PAGE) else {
            return;
        };
        assert_eq!(page.more, None);
        assert_eq!(page.items.last(), Some(&inst(p)), "{what}: between");
    }

    pub fn check_previous_utc(d: r::Dialect, text: &str, at: T) {
        if !check_class(d, text) {
            return;
        }
        let rc = r::RefCron::parse(d, text).unwrap();
        let plan = Cron::parse(od(d), text).unwrap().compile().unwrap();
        let (t, span) = (secs(at), 3 * 366 * 86400);
        let want = rc.previous_utc(t, span);
        let what = format!("{d:?} {text:?} previous {at:?}");
        check_previous(&rc, &plan, want, (t, span), &what);
    }

    pub fn check_previous_zoned(
        d: r::Dialect,
        text: &str,
        (name, year, idx): (&'static str, i32, usize),
        pol: Option<(Gap, Overlap)>,
        shift: i64,
    ) {
        if !check_class(d, text) || (d == r::Dialect::EventBridge && pol.is_none()) {
            return;
        }
        let y0 = secs((year, 1, 1, 0, 0, 0));
        let y1 = secs((year + 1, 1, 1, 0, 0, 0));
        let changes = kit::changes(name, y0, y1);
        let (t, span) = (changes[idx % changes.len()].0 + shift, 40 * 86400);
        let rc = r::RefCron::parse(d, text).unwrap();
        let want = rc.previous_zoned(&rz_for(name, t - span, t), rpolicy(pol), t, span);
        let zone = IanaZone::load(name).unwrap().as_zone();
        let plan = Cron::parse(od(d), text).unwrap();
        let plan = plan.compile_in(zone, policy(pol)).unwrap();
        let what = format!("{d:?} {text:?} {name} {pol:?} previous {t}");
        check_previous(&rc, &plan, want, (t, span), &what);
    }

    pub fn check_previous_table(
        d: r::Dialect,
        text: &str,
        (first, changes): (i64, Vec<(i64, i64)>),
        pol: Option<(Gap, Overlap)>,
        (idx, shift): (usize, i64),
    ) {
        if !check_class(d, text) || (d == r::Dialect::EventBridge && pol.is_none()) {
            return;
        }
        let (model, zone) = table(first, &changes);
        let (t, span) = (changes[idx % changes.len()].0 + shift, 40 * 86400);
        let rc = r::RefCron::parse(d, text).unwrap();
        let want = rc.previous_zoned(&model, rpolicy(pol), t, span);
        let plan = Cron::parse(od(d), text).unwrap();
        let plan = plan.compile_in(zone, policy(pol)).unwrap();
        let what = format!("{d:?} {text:?} {first} {changes:?} {pol:?} previous {t}");
        check_previous(&rc, &plan, want, (t, span), &what);
    }

    /// Larger than any list compared here, so a query must fit one page.
    const PAGE: Limits = Limits {
        work: WORK,
        items: 60_000,
    };

    pub fn check_class(d: r::Dialect, text: &str) -> bool {
        let want = ref_class(d, text);
        let got = occ_class(d, text);
        assert_eq!(got, want, "{d:?} {text:?}");
        want == Class::Ok
    }

    fn check_next(want: Option<i64>, end: i64, got: Next, what: &str) {
        match (want, got) {
            (Some(x), Next::At(i)) => assert_eq!(i.unix_seconds(), x, "{what}"),
            (Some(x), other) => panic!("{what}: expected {x}, got {other:?}"),
            (None, Next::At(i)) => {
                assert!(i.unix_seconds() > end, "{what}: extra {}", i.unix_seconds())
            }
            (None, _) => {}
        }
    }

    pub fn check_local(d: r::Dialect, text: &str, at: T, probes: &[T]) {
        if !check_class(d, text) {
            return;
        }
        let rc = r::RefCron::parse(d, text).unwrap();
        let c = Cron::parse(od(d), text).unwrap();
        assert_eq!(c.source(), text);
        // next_local from a random label, bounded horizon.
        let horizon = nd((at.0 + 8, 12, 31, 23, 59, 59));
        let after = nd(at);
        let want = rc.next_local(after, horizon);
        let got = c.next_local(ldt(at), WORK).unwrap();
        match (want, got) {
            (Some(w), Some(g)) => {
                assert_eq!(nd_tuple(w), ldt_tuple(g), "{d:?} {text:?} after {at:?}")
            }
            (Some(w), None) => panic!("{d:?} {text:?} after {at:?}: want {w}, got none"),
            (None, Some(g)) => assert!(
                nd(ldt_tuple(g)) > horizon,
                "{d:?} {text:?} after {at:?}: extra {g:?}"
            ),
            (None, None) => {}
        }
        // Chain two more steps when the first exists.
        if let Some(w) = want {
            let want2 = rc.next_local(w, horizon);
            let got2 = c.next_local(ldt(nd_tuple(w)), WORK).unwrap();
            if let (Some(a), Some(b)) = (want2, got2) {
                assert_eq!(nd_tuple(a), ldt_tuple(b), "{text:?} second step");
            }
        }
        // matches_local on probes, plus the successor and its neighbours.
        let mut all: Vec<T> = probes.to_vec();
        if let Some(w) = want {
            let t = nd_tuple(w);
            all.push(t);
            all.push(nd_tuple(w + chrono::Duration::seconds(1)));
            all.push(nd_tuple(w - chrono::Duration::seconds(1)));
            all.push(nd_tuple(w - chrono::Duration::minutes(1)));
            all.push(nd_tuple(w + chrono::Duration::days(1)));
        }
        for p in all {
            let w = rc.matches(p.0, p.1, p.2, p.3, p.4, p.5);
            assert_eq!(c.matches_local(ldt(p)), w, "{d:?} {text:?} matches {p:?}");
        }
    }

    pub fn check_utc(d: r::Dialect, text: &str, at: T, window: (i64, u8)) {
        if !check_class(d, text) {
            return;
        }
        let rc = r::RefCron::parse(d, text).unwrap();
        let c = Cron::parse(od(d), text).unwrap();
        let plan = c.compile().unwrap();
        let after = secs(at);
        let span = 8 * 366 * 86400;
        let want = rc.next_utc(after, span);
        let got = plan.next(inst(after), WORK).unwrap();
        check_next(
            want,
            after + span,
            got,
            &format!("{d:?} {text:?} next after {at:?}"),
        );
        // A page around the instant.
        let mut len = [3600i64, 86400, 3 * 86400][window.1 as usize % 3];
        let lo = after + window.0;
        let mut items = rc.utc_instants(lo, lo + len);
        if items.len() > 20_000 {
            len = 3600;
            items = rc.utc_instants(lo, lo + len);
            if items.len() > 20_000 {
                return;
            }
        }
        let window = lo..lo + len;
        let what = format!("{d:?} {text:?} between {lo}+{len}");
        assert_eq!(kit::pages(&plan, &window, PAGE), items, "{what}");
        // Membership of each item (sampled) and of its neighbours.
        let set: std::collections::BTreeSet<i64> = items.iter().copied().collect();
        let sampled = items.iter().enumerate().take(40);
        let sampled = sampled.filter(|(i, _)| i % 3 == 0 || items.len() < 10);
        let probes = sampled.flat_map(|(_, x)| [*x, *x - 1, *x + 1, *x + 60]);
        kit::membership(&plan, &window, probes, |p| set.contains(&p), WORK, &what);
    }

    pub fn check_zoned(
        d: r::Dialect,
        text: &str,
        zc: (&'static str, i32, usize),
        pol: Option<(Gap, Overlap)>,
        before: u32,
        after_w: u32,
        pick: u32,
    ) {
        if !check_class(d, text) {
            return;
        }
        let rc = r::RefCron::parse(d, text).unwrap();
        let (name, year, idx) = zc;
        let y0 = secs((year, 1, 1, 0, 0, 0));
        let y1 = secs((year + 1, 1, 1, 0, 0, 0));
        let trs = kit::changes(name, y0, y1);
        let (t, _, _) = trs[idx % trs.len()];
        // Window around the transition, narrower for dense expressions.
        let dense = rc.time_count() > 2000;
        let (b, a) = if dense {
            (i64::from(before % 600) + 1, i64::from(after_w % 600) + 1)
        } else {
            (
                i64::from(before % 40000) + 1,
                i64::from(after_w % 40000) + 1,
            )
        };
        let (lo, hi) = (t - b, t + a);
        let rz = r::RefZone::load(name, lo, hi);
        let want = rc.zoned_instants(&rz, rpolicy(pol), lo, hi);
        let c = Cron::parse(od(d), text).unwrap();
        let z = IanaZone::load(name).unwrap();
        let compiled = c.compile_in(z.as_zone(), policy(pol));
        if d == r::Dialect::EventBridge && pol.is_none() {
            assert!(matches!(compiled, Err(Error::Unsupported(_))));
            return;
        }
        let want = match want {
            Ok(w) => w,
            // Vixie's exactly-three-hours-backward case: where evaluation
            // fails is not specified, so nothing is compared.
            Err(r::RefError::Unsupported) => return,
            Err(e) => panic!("model failed: {e:?}"),
        };
        let plan = compiled.unwrap();
        if want.len() > 20_000 {
            return;
        }
        let window = lo..hi;
        let what = format!("{d:?} {text:?} {name} {pol:?} [{lo},{hi})");
        assert_eq!(kit::pages(&plan, &window, PAGE), want, "{what}");
        // Strict successor from a point inside the window.
        let from = lo + i64::from(pick) % (hi - lo);
        let span = 40 * 86400;
        let w_next = rc
            .next_zoned(&rz_for(name, from, from + span), rpolicy(pol), from, span)
            .unwrap();
        let g_next = plan.next(inst(from), WORK).unwrap();
        check_next(
            w_next,
            from + span,
            g_next,
            &format!("{d:?} {text:?} {name} next {from}"),
        );
        // Membership around items.
        let set: std::collections::BTreeSet<i64> = want.iter().copied().collect();
        let probes = want.iter().take(24).flat_map(|x| [*x, *x - 1, *x + 1]);
        kit::membership(&plan, &window, probes, |p| set.contains(&p), WORK, &what);
    }

    fn rz_for(name: &str, lo: i64, hi: i64) -> r::RefZone {
        r::RefZone::load(name, lo, hi)
    }

    // ------------------------------------------------ changes of a day

    /// `(zone, instant, offset before, offset after)`
    type Wide = (&'static str, i64, i64, i64);

    /// Every bundled change of 23 hours or more, each once.
    fn wide_changes() -> Vec<Wide> {
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for name in jiff_tzdb::available() {
            let years = secs((1800, 1, 1, 0, 0, 0))..secs((2100, 1, 1, 0, 0, 0));
            for change in kit::changes(name, years.start, years.end) {
                let (at, before, after) = change;
                if (after - before).abs() >= 23 * 3600 && seen.insert(change) {
                    out.push((name, at, before, after));
                }
            }
        }
        assert!(out.len() > 10, "{out:?}");
        out
    }

    /// A bundled change, or one that only a caller's table can hold: any two
    /// offsets on either side of UTC that are a day or more apart.
    fn wide_change() -> impl Strategy<Value = Wide> {
        let table = (-86_399i64..=0, 86_400i64..=172_798, any::<bool>());
        let table = table.prop_map(|(west, width, gap)| {
            let east = (west + width).min(86_399);
            let west = west.min(east - 86_400);
            let (before, after) = if gap { (west, east) } else { (east, west) };
            ("", secs((2025, 6, 10, 7, 0, 0)), before, after)
        });
        prop_oneof![3 => prop::sample::select(wide_changes()), 1 => table]
    }

    /// Labels at some hours, on every day or on a few days around the change.
    #[derive(Clone, Debug)]
    struct Sparse {
        minute: i64,
        hours: Vec<i64>,
        /// Days from the one that holds the change in UTC.
        days: Option<Vec<i64>>,
    }

    fn sparse() -> impl Strategy<Value = Sparse> {
        let hours = prop_oneof![
            4 => prop::collection::btree_set(0i64..24, 1..4),
            1 => Just((0..24).collect()),
        ];
        let days = prop::option::of(prop::collection::btree_set(-5i64..=5, 1..5));
        // The first second of a day left out decides the bound of a search.
        let minute = prop_oneof![Just(0), 0i64..60];
        (minute, hours, days).prop_map(|(minute, hours, days)| Sparse {
            minute,
            hours: hours.into_iter().collect(),
            days: days.map(|d| d.into_iter().collect()),
        })
    }

    impl Sparse {
        /// The expression, and its labels for three weeks either side.
        fn read(&self, at: i64) -> (String, Vec<i64>) {
            let list = |v: Vec<u32>| {
                let v: Vec<_> = v.iter().map(u32::to_string).collect();
                v.join(",")
            };
            let today = at.div_euclid(86_400);
            // `secs` counts civil time, so this is the day of the month.
            let date = |day: i64| {
                let day = chrono::DateTime::from_timestamp(day * 86_400, 0).unwrap();
                chrono::Datelike::day(&day)
            };
            let dates = self
                .days
                .as_ref()
                .map(|d| d.iter().map(|d| date(today + d)).collect::<Vec<_>>());
            let mut labels = Vec::new();
            for day in today - 21..=today + 21 {
                if dates.as_ref().is_none_or(|d| d.contains(&date(day))) {
                    let clock = |h: &i64| day * 86_400 + h * 3600 + self.minute * 60;
                    labels.extend(self.hours.iter().map(clock));
                }
            }
            let hours = list(self.hours.iter().map(|&h| h as u32).collect());
            let dates = dates.map_or("*".into(), |mut dates| {
                dates.sort_unstable();
                list(dates)
            });
            (format!("{} {hours} {dates} * *", self.minute), labels)
        }
    }

    /// The labels resolved by "Labels that a window needs" in docs/cron.md:
    /// each instant, and the two projections of each rejected label.
    struct Resolved {
        hits: std::collections::BTreeSet<i64>,
        rejected: Vec<(i64, i64, Error)>,
    }

    impl Resolved {
        fn new(
            labels: &[i64],
            (_, at, before, after): Wide,
            (gap, overlap): (Gap, Overlap),
        ) -> Self {
            let mut out = Self {
                hits: Default::default(),
                rejected: Vec::new(),
            };
            for label in labels {
                let (old, new) = (label - before, label - after);
                match (old < at, new >= at) {
                    (true, false) => out.hits.extend([old]),
                    (false, true) => out.hits.extend([new]),
                    // Neither offset shows the label, so new < at <= old.
                    (false, false) => match gap {
                        Gap::Skip => {}
                        Gap::ShiftForward => out.hits.extend([old]),
                        Gap::ShiftBackward => out.hits.extend([new]),
                        Gap::Transition => out.hits.extend([at]),
                        Gap::Error => out.rejected.push((new, old, Error::MissingTime)),
                    },
                    (true, true) => match overlap {
                        Overlap::Earlier => out.hits.extend([old]),
                        Overlap::Later => out.hits.extend([new]),
                        Overlap::Both => out.hits.extend([old, new]),
                        Overlap::Skip => {}
                        Overlap::Error => out.rejected.push((old, new, Error::RepeatedTime)),
                    },
                }
            }
            out
        }
        /// The first `items` in the window and whether there are more.
        fn page(&self, lo: i64, hi: i64, items: usize) -> Result<(Vec<i64>, bool), Error> {
            let mut hits: Vec<_> = self.hits.range(lo..hi).copied().collect();
            let cutoff = hits.get(items).copied().unwrap_or(hi);
            for (first, last, error) in &self.rejected {
                if *first < cutoff && *last >= lo {
                    return Err(error.clone());
                }
            }
            let more = hits.len() > items;
            hits.truncate(items);
            Ok((hits, more))
        }
        /// The greatest hit before `t`. See "Previous occurrence".
        fn last(&self, t: i64) -> Result<Option<i64>, Error> {
            let hit = self.hits.range(..t).next_back().copied();
            for (first, last, error) in &self.rejected {
                if *first < t && hit.is_none_or(|hit| *last > hit) {
                    return Err(error.clone());
                }
            }
            Ok(hit)
        }
    }

    /// How to place a window, by the instants that decide which labels it
    /// needs. `pick` chooses a label of the gap or overlap, `edge` the distance
    /// from its projection and `room` the rest.
    #[derive(Clone, Copy, Debug)]
    struct Aim {
        /// Whether the end or the start of the window is at a projection.
        end: bool,
        pick: usize,
        edge: i64,
        room: i64,
    }

    fn aim() -> impl Strategy<Value = Aim> {
        let edge = prop_oneof![3 => 0i64..=2, 1 => -90_000i64..90_000];
        (
            prop::bool::weighted(0.75),
            any::<usize>(),
            edge,
            0i64..260_000,
        )
            .prop_map(|(end, pick, edge, room)| Aim {
                end,
                pick,
                edge,
                room,
            })
    }

    impl Aim {
        /// The needed labels end at the first projections of a change and start
        /// at the last ones. An engine that knows the offsets near `lo` knows
        /// them for four days, so most windows start before that.
        fn window(self, labels: &[i64], (_, at, before, after): Wide) -> (i64, i64) {
            let (min, max) = (before.min(after), before.max(after));
            let inside: Vec<_> = labels
                .iter()
                .filter(|l| (at + min..at + max).contains(l))
                .collect();
            let label = match inside.len() {
                0 => at + min + (max - min) / 2,
                n => *inside[self.pick % n],
            };
            if self.end {
                let hi = label - max + self.edge;
                ((at - 3 * 86_400 - self.room).min(hi - 1), hi)
            } else {
                let lo = label - min + self.edge - 1;
                (lo, lo + 1 + self.room)
            }
        }
    }

    fn check_wide(change: Wide, sparse: &Sparse, pol: (Gap, Overlap), aim: Aim, items: usize) {
        use occura::recurrence::temporal::{CronString, Spec};
        use occura::recurrence::{Length, Occurrences};
        let (name, at, before, after) = change;
        let (text, labels) = sparse.read(at);
        let want = Resolved::new(&labels, change, pol);
        let (lo, hi) = aim.window(&labels, change);
        let window = inst(lo)..inst(hi);
        let shift = Transition {
            at: inst(at),
            offset: after as i32,
        };
        let label = if name.is_empty() { "Test" } else { name };
        let mut zones = vec![Zone::new(label, "1", before as i32, &[shift]).unwrap()];
        if !name.is_empty() {
            zones.push(IanaZone::load(name).unwrap().as_zone());
        }
        for (i, zone) in zones.into_iter().enumerate() {
            let what = format!("{text:?} {change:?} zone {i} {pol:?} [{lo},{hi}) by {items}");
            let limits = |items| Limits { items, work: WORK };
            let cron = Cron::parse(OD::Posix2017, &text).unwrap();
            let plan = cron.compile_in(zone.clone(), policy(Some(pol))).unwrap();
            let unix = |t: occura::recurrence::Instant| t.unix_seconds();
            for items in [items, 1000] {
                let page = plan.between(window.clone(), limits(items));
                let page =
                    page.map(|p| (p.items.into_iter().map(unix).collect(), p.more.is_some()));
                assert_eq!(page, want.page(lo, hi, items), "between {what}");
                // All starts of the window are in progress at its last second,
                // and the cursor is the second before it.
                let long = plan.clone().lasting(Length::nominal(9, 0)).unwrap();
                let cursor = (inst(lo - 1), inst(lo - 1));
                let page = long.resume_overlapping(inst(hi - 1)..inst(hi), cursor, limits(items));
                let page = page.map(|p| {
                    let starts = p.items().iter().map(|item| unix(item.start()));
                    (starts.collect(), p.more().is_some())
                });
                assert_eq!(page, want.page(lo, hi, items), "overlapping {what}");
            }
            let first = |hi| {
                want.page(lo, hi, 0)
                    .map(|_| want.hits.range(lo..hi).next().copied())
            };
            let got = Occurrences::first_in(&plan, window.clone(), WORK);
            assert_eq!(got.map(|t| t.map(unix)), first(hi), "first_in {what}");
            // Without an end the search can leave the three weeks of `want`.
            let ahead = first(at + 14 * 86_400);
            if ahead != Ok(None) {
                let got = plan.next(inst(lo - 1), WORK);
                let ahead = ahead.map(|t| Next::At(inst(t.unwrap())));
                assert_eq!(got, ahead, "next {what}");
            }
            let back = want.last(hi);
            if back
                .as_ref()
                .is_ok_and(|t| t.is_none_or(|t| t < at - 14 * 86_400))
            {
                // The same behind.
            } else {
                let got = plan.previous(inst(hi), WORK);
                let back = back.map(|t| Next::At(inst(t.unwrap())));
                assert_eq!(got, back, "previous {what}");
            }
            // A spec starts in 1970 at the earliest.
            if lo > 0 {
                let string = CronString::parse(&text).unwrap();
                let spec = Spec::new().cron_string(string).unwrap();
                let compile =
                    |spec: Spec| spec.compile_in(zone.clone(), policy(Some(pol))).unwrap();
                let page = compile(spec.clone()).between(window.clone(), limits(1000));
                let page =
                    page.map(|p| (p.items.into_iter().map(unix).collect(), p.more.is_some()));
                assert_eq!(page, want.page(lo, hi, 1000), "spec {what}");
                let got = compile(spec.ending(inst(hi - 1))).next(inst(lo - 1), WORK);
                let next = first(hi).map(|t| t.map_or(Next::Exhausted, |t| Next::At(inst(t))));
                assert_eq!(got, next, "ending spec {what}");
            }
        }
    }

    // ------------------------------------------------------- properties

    proptest! {
        #![proptest_config(config(400))]

        /// Parse classification agrees on generated and arbitrary input.
        #[test]
        fn classification(dt in dt_any()) {
            check_class(dt.0, &dt.1);
        }

        #[test]
        fn classification_odd(dt in dt_odd()) {
            check_class(dt.0, &dt.1);
        }

        /// Arbitrary short strings from the cron alphabet.
        #[test]
        fn classification_fuzz(d in dialect(), text in "[0-9a-zA-Z*?,/#@()L \t$~;-]{0,40}") {
            check_class(d, &text);
        }

        #[test]
        fn local_next_and_matches(
            dt in dt_any(),
            at in label(),
            probes in prop::collection::vec(label(), 0..6),
        ) {
            check_local(dt.0, &dt.1, at, &probes);
        }

        #[test]
        fn utc_plan(
            dt in dt_any(),
            at in label(),
            off in -90_000i64..90_000,
            w in 0u8..3,
        ) {
            check_utc(dt.0, &dt.1, at, (off, w));
        }

        #[test]
        fn previous_utc(dt in dt_any(), at in label()) {
            check_previous_utc(dt.0, &dt.1, at);
        }

        #[test]
        fn previous_zoned(
            dt in dt_strict(),
            zc in zone_case(),
            pol in prop::option::of(policy_with_errors()),
            shift in -100_000i64..100_000,
        ) {
            check_previous_zoned(dt.0, &dt.1, zc, pol, shift);
        }

        #[test]
        fn previous_in_a_table(
            dt in dt_strict(),
            zone in any_table(),
            pol in prop::option::of(policy_with_errors()),
            at in (0usize..3, -200_000i64..200_000),
        ) {
            check_previous_table(dt.0, &dt.1, zone, pol, at);
        }
    }

    /// The cases are quick, and few of them have a window that ends within a
    /// second of the bound of a search.
    fn many(default_cases: u32) -> ProptestConfig {
        let config = config(default_cases);
        ProptestConfig {
            cases: config.cases.saturating_mul(20),
            ..config
        }
    }

    /// Windows that end or start at a projection of a label that a change of a
    /// day or more leaves out or repeats, under every policy. `proptest!` would
    /// put `PROPTEST_CASES` in the place of the number from `many`.
    #[test]
    fn wide_changes_by_definition() {
        let cases = || {
            (
                wide_change(),
                sparse(),
                policy_with_errors(),
                aim(),
                1usize..5,
            )
        };
        kit::on_every_core(
            many(1000),
            file!(),
            cases,
            |(change, sparse, pol, aim, items)| {
                check_wide(change, &sparse, pol, aim, items);
            },
        );
    }

    proptest! {
        #![proptest_config(config(120))]

        /// Zoned queries around real transitions, dialect default policy.
        #[test]
        fn zoned_default(
            dt in dt_any(),
            zc in zone_case(),
            before in 0u32..100_000,
            after in 0u32..100_000,
            pick in 0u32..100_000,
            pol in prop::option::of(any_policy()),
        ) {
            check_zoned(dt.0, &dt.1, zc, pol, before, after, pick);
        }

        /// Same, with policies always explicit.
        #[test]
        fn zoned_explicit(
            dt in dt_any(),
            zc in zone_case(),
            before in 0u32..100_000,
            after in 0u32..100_000,
            pick in 0u32..100_000,
            pol in any_policy(),
        ) {
            check_zoned(dt.0, &dt.1, zc, Some(pol), before, after, pick);
        }
    }

    /// Heavy sweeps: more cases, longer horizons.
    mod heavy {
        use super::*;
        proptest! {
            #![proptest_config(config(4000))]

            #[test]
            #[ignore]
            fn classification_sweep(dt in dt_any()) {
                check_class(dt.0, &dt.1);
            }

            #[test]
            #[ignore]
            fn classification_odd_sweep(dt in dt_odd()) {
                check_class(dt.0, &dt.1);
            }

            #[test]
            #[ignore]
            fn local_sweep(
                dt in dt_strict(),
                at in label(),
                probes in prop::collection::vec(label(), 0..6),
            ) {
                check_local(dt.0, &dt.1, at, &probes);
            }

            #[test]
            #[ignore]
            fn zoned_sweep(
                dt in dt_strict(),
                zc in zone_case(),
                before in 0u32..100_000,
                after in 0u32..100_000,
                pick in 0u32..100_000,
                pol in prop::option::of(any_policy()),
            ) {
                check_zoned(dt.0, &dt.1, zc, pol, before, after, pick);
            }

            #[test]
            #[ignore]
            fn previous_zoned_sweep(
                dt in dt_strict(),
                zc in zone_case(),
                pol in prop::option::of(policy_with_errors()),
                shift in -100_000i64..100_000,
            ) {
                check_previous_zoned(dt.0, &dt.1, zc, pol, shift);
            }

            #[test]
            #[ignore]
            fn previous_table_sweep(
                dt in dt_strict(),
                zone in any_table(),
                pol in prop::option::of(policy_with_errors()),
                at in (0usize..3, -200_000i64..200_000),
            ) {
                check_previous_table(dt.0, &dt.1, zone, pol, at);
            }
        }
    }
}

/// One sparse rule walked across 230 years in both engines.
#[test]
#[ignore]
fn sparse_leap_day_walk() {
    // `0 0 0 29 2 ?` in Quartz has year default 1970-2199. Compare the model
    // and Occura on every leap day.
    let rc = r::RefCron::parse(r::Dialect::Quartz, "0 0 0 29 2 ?").unwrap();
    let c = Cron::parse(OD::Quartz, "0 0 0 29 2 ?").unwrap();
    let mut cur = ldt((1970, 1, 1, 0, 0, 0));
    let mut rcur = nd((1970, 1, 1, 0, 0, 0));
    loop {
        let w = rc.next_local(rcur, nd((2199, 12, 31, 23, 59, 59)));
        let g = c.next_local(cur, WORK).unwrap();
        match (w, g) {
            (Some(w), Some(g)) => {
                assert_eq!(nd_tuple(w), ldt_tuple(g));
                rcur = w;
                cur = g;
            }
            (None, None) => break,
            other => panic!("{other:?}"),
        }
    }
}
