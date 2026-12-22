//! Dialect grammars. Each parser lowers its input to the shared `Fields`.
//! An `Invalid` part wins over an `Unsupported` part. See docs/cron.md.
use super::super::{Error, Reason};
use super::fields::{DayRule, Dom, Dow, Fields, FIRST_YEAR, LAST_YEAR};
use super::Dialect;
use alloc::vec::Vec;

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

const ALL_DAYS: u64 = 0xFFFF_FFFE;
const ALL_MONTHS: u64 = 0x1FFE;
const ALL_WEEKDAYS: u8 = 0x7F;

/// A parsed expression and whether Vixie treats it as a wildcard job.
#[derive(Debug)]
pub(super) struct Parsed {
    pub fields: Fields,
    pub wildcard: bool,
}

/// Records the first unsupported construct while parsing continues, so
/// that a later invalid part still decides the result.
#[derive(Default)]
struct Verdict(Option<Reason>);
impl Verdict {
    fn unsupported(&mut self, why: Reason) {
        self.0.get_or_insert(why);
    }
    fn finish(self, parsed: Parsed) -> Result<Parsed, Error> {
        match self.0 {
            Some(why) => Err(Error::Unsupported(why)),
            None => Ok(parsed),
        }
    }
}

fn invalid<T>(why: Reason) -> Result<T, Error> {
    Err(Error::Invalid(why))
}

/// Bits `lo, lo+step, …` up to `hi`, for values below 64.
fn span(lo: u64, hi: u64, step: u64) -> u64 {
    debug_assert!(step > 0 && hi < 64);
    let mut bits = 0;
    let mut v = lo;
    while v <= hi {
        bits |= 1 << v;
        v = v.saturating_add(step);
    }
    bits
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Decimal value of ASCII digits, saturating.
fn number(s: &str) -> u64 {
    s.bytes().fold(0u64, |n, b| {
        n.saturating_mul(10).saturating_add(u64::from(b - b'0'))
    })
}

fn name_index(names: &[&str], s: &str) -> Option<u64> {
    names
        .iter()
        .position(|n| n.eq_ignore_ascii_case(s))
        .map(|i| i as u64)
}

fn blank_fields(text: &str) -> Vec<&str> {
    text.split([' ', '\t']).filter(|f| !f.is_empty()).collect()
}

pub(super) fn parse(dialect: Dialect, text: &str) -> Result<Parsed, Error> {
    if text.len() > 1024 {
        return Err(Error::InputLimit);
    }
    match dialect {
        Dialect::Posix2017 => posix(text),
        Dialect::Vixie => vixie(text),
        Dialect::Quartz => quartz(text),
        Dialect::EventBridge => eventbridge(text),
        Dialect::Kubernetes => kubernetes(text),
    }
}

fn fields(clock: [u64; 3], dom: Dom, months: u64, dow: Dow, rule: DayRule) -> Fields {
    Fields {
        seconds: clock[0],
        minutes: clock[1],
        hours: clock[2] as u32,
        months: months as u16,
        years: None,
        dom,
        dow,
        rule,
    }
}

fn dom_days(bits: u64) -> Dom {
    Dom {
        days: bits as u32,
        ..Dom::default()
    }
}

/// Weekday bits with 0 = Sunday, from value bits in which `sunday` is
/// Sunday.
fn dow_days(bits: u64, sunday: u32) -> Dow {
    let mut days = 0u8;
    for v in 0..64u32 {
        if bits & (1 << v) != 0 {
            days |= 1 << ((v + 7 - sunday) % 7);
        }
    }
    Dow {
        days,
        ..Dow::default()
    }
}

/// A macro or descriptor at minute 0 of midnight (or of every hour). A day
/// field that holds every value is starred.
fn macro_fields(hourly: bool, dom: u64, months: u64, dow: u8) -> Fields {
    let rule = if dom == ALL_DAYS || dow == ALL_WEEKDAYS {
        DayRule::All
    } else {
        DayRule::Either
    };
    let hours = if hourly { 0xFF_FFFF } else { 1 };
    let dow = Dow {
        days: dow,
        ..Dow::default()
    };
    fields([1, 1, hours], dom_days(dom), months, dow, rule)
}

/// `@yearly` … `@hourly`, shared by Vixie macros and robfig descriptors.
fn named_schedule(text: &str) -> Option<Fields> {
    Some(match text {
        "@yearly" | "@annually" => macro_fields(false, 1 << 1, 1 << 1, ALL_WEEKDAYS),
        "@monthly" => macro_fields(false, 1 << 1, ALL_MONTHS, ALL_WEEKDAYS),
        "@weekly" => macro_fields(false, ALL_DAYS, ALL_MONTHS, 1),
        "@daily" | "@midnight" => macro_fields(false, ALL_DAYS, ALL_MONTHS, ALL_WEEKDAYS),
        "@hourly" => macro_fields(true, ALL_DAYS, ALL_MONTHS, ALL_WEEKDAYS),
        _ => return None,
    })
}

// ---------------------------------------------------------------- POSIX

fn posix(text: &str) -> Result<Parsed, Error> {
    let fs = blank_fields(text);
    if fs.len() != 5 {
        return invalid(Reason::CronFiveFields);
    }
    let mut verdict = Verdict::default();
    let bounds = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 6)];
    let mut bits = [0u64; 5];
    for (i, f) in fs.iter().enumerate() {
        let (lo, hi) = bounds[i];
        if *f == "*" {
            bits[i] = span(lo, hi, 1);
            continue;
        }
        for item in f.split(',') {
            let (a, b) = item.split_once('-').unwrap_or((item, item));
            if !digits(a) || !digits(b) {
                return invalid(Reason::CronPosixItem);
            }
            let (a, b) = (number(a), number(b));
            if !(lo..=hi).contains(&a) || !(lo..=hi).contains(&b) {
                return invalid(Reason::CronValueRange);
            }
            if a > b {
                verdict.unsupported(Reason::CronDescendingRange);
                continue;
            }
            bits[i] |= span(a, b, 1);
        }
    }
    let restricted = |i: usize| fs[i] != "*";
    let rule = if restricted(4) && (restricted(2) || restricted(3)) {
        DayRule::Posix
    } else {
        DayRule::All
    };
    let f = fields(
        [1, bits[0], bits[1]],
        dom_days(bits[2]),
        bits[3],
        dow_days(bits[4], 0),
        rule,
    );
    verdict.finish(Parsed {
        fields: f,
        wildcard: false,
    })
}

// ---------------------------------------------------------------- Vixie

struct Bounds {
    min: u64,
    max: u64,
    names: &'static [&'static str],
}

/// End of the maximal run of ASCII letters and digits at `i`.
fn token(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() && b[j].is_ascii_alphanumeric() {
        j += 1;
    }
    j
}

/// A number of at most ten characters below 2^31, or a name of the
/// field. `Ok(None)` marks a token whose reading differs by version.
fn vixie_value(t: &str, f: &Bounds, names: bool) -> Result<Option<u64>, Error> {
    if t.len() > 10 {
        return Ok(None);
    }
    let v = if digits(t) {
        number(t)
    } else if let Some(i) = names.then(|| name_index(f.names, t)).flatten() {
        i + f.min
    } else {
        return invalid(Reason::CronToken);
    };
    Ok((v <= i32::MAX as u64).then_some(v))
}

/// A range end: a value in the field, or `None` if unsupported.
fn vixie_end(t: &str, f: &Bounds, verdict: &mut Verdict) -> Result<Option<u64>, Error> {
    match vixie_value(t, f, true)? {
        Some(v) if (f.min..=f.max).contains(&v) => Ok(Some(v)),
        Some(_) => invalid(Reason::CronValueRange),
        None => {
            verdict.unsupported(Reason::CronLongToken);
            Ok(None)
        }
    }
}

/// No item can begin at `i`. Every version rejects that, except that
/// cronie reads `~` as a random choice.
fn no_item(b: &[u8], i: usize, verdict: &mut Verdict) -> Result<Option<(u64, usize)>, Error> {
    if b.get(i) == Some(&b'~') {
        verdict.unsupported(Reason::CronRandomItem);
        return Ok(None);
    }
    invalid(Reason::CronMissingToken)
}

/// One item from `i`. Returns its bits and the index after it, which is
/// the end or a comma, or `None` once the rest of the field is
/// unsupported.
fn vixie_item(
    text: &str,
    i: usize,
    f: &Bounds,
    verdict: &mut Verdict,
) -> Result<Option<(u64, usize)>, Error> {
    let b = text.as_bytes();
    // `(1, 0)` stands for a range already reported as unsupported.
    let (lo, hi, mut j, single) = if b.get(i) == Some(&b'*') {
        (f.min, f.max, i + 1, false)
    } else {
        let e = token(b, i);
        if e == i {
            return no_item(b, i, verdict);
        }
        let a = vixie_end(&text[i..e], f, verdict)?;
        match b.get(e) {
            Some(b'-') => {
                let s = e + 1;
                let e = token(b, s);
                if e == s {
                    return invalid(Reason::CronMissingRangeEnd);
                }
                let z = vixie_end(&text[s..e], f, verdict)?;
                match (a, z) {
                    (Some(a), Some(z)) => (a, z, e, false),
                    _ => (1, 0, e, false),
                }
            }
            Some(b'/') => return invalid(Reason::CronStepOnValue),
            _ => {
                let a = a.unwrap_or(0);
                (a, a, e, true)
            }
        }
    };
    let mut step = Some(1);
    if !single && b.get(j) == Some(&b'/') {
        let s = j + 1;
        let e = token(b, s);
        if e == s {
            return invalid(Reason::CronMissingStep);
        }
        step = match vixie_value(&text[s..e], f, false)? {
            Some(0) => return invalid(Reason::CronZeroStep),
            Some(n) => Some(n),
            None => {
                verdict.unsupported(Reason::CronLongToken);
                None
            }
        };
        j = e;
    }
    if j < b.len() && b[j] != b',' {
        // Debian ignores the rest of the field; other versions reject it.
        verdict.unsupported(Reason::CronTrailingCharacters);
        return Ok(None);
    }
    let Some(step) = step else {
        return Ok(Some((0, j)));
    };
    if lo > hi {
        verdict.unsupported(Reason::CronDescendingRange);
        return Ok(Some((0, j)));
    }
    if lo < hi && step > hi - f.min {
        verdict.unsupported(Reason::CronStepExceedsRange);
        return Ok(Some((0, j)));
    }
    Ok(Some((span(lo, hi, step), j)))
}

fn vixie_field(text: &str, f: &Bounds, verdict: &mut Verdict) -> Result<u64, Error> {
    if text == "$" && f.max == 31 {
        // Vixie master reads `$` as the last day of the month.
        verdict.unsupported(Reason::CronDollarDay);
        return Ok(0);
    }
    let mut bits = 0;
    let mut i = 0;
    while let Some((item, next)) = vixie_item(text, i, f, verdict)? {
        bits |= item;
        if next == text.len() {
            break;
        }
        i = next + 1;
    }
    Ok(bits)
}

fn vixie(text: &str) -> Result<Parsed, Error> {
    let trimmed = text.trim_matches([' ', '\t']);
    if trimmed.starts_with('@') {
        if trimmed == "@reboot" {
            return Err(Error::Unsupported(Reason::CronReboot));
        }
        return match named_schedule(trimmed) {
            Some(fields) => Ok(Parsed {
                fields,
                wildcard: trimmed == "@hourly",
            }),
            None => invalid(Reason::CronMacro),
        };
    }
    let fs = blank_fields(text);
    if fs.len() != 5 {
        return invalid(Reason::CronFiveFields);
    }
    let specs = [
        Bounds {
            min: 0,
            max: 59,
            names: &[],
        },
        Bounds {
            min: 0,
            max: 23,
            names: &[],
        },
        Bounds {
            min: 1,
            max: 31,
            names: &[],
        },
        Bounds {
            min: 1,
            max: 12,
            names: &MONTHS,
        },
        Bounds {
            min: 0,
            max: 7,
            names: &WEEKDAYS,
        },
    ];
    let mut verdict = Verdict::default();
    let mut bits = [0u64; 5];
    for i in 0..5 {
        bits[i] = vixie_field(fs[i], &specs[i], &mut verdict)?;
    }
    let star = |i: usize| fs[i].starts_with('*');
    let rule = if star(2) || star(4) {
        DayRule::All
    } else {
        DayRule::Either
    };
    // Weekday 7 is Sunday.
    let dow = (bits[4] | bits[4] >> 7) & 0x7F;
    let f = fields(
        [1, bits[0], bits[1]],
        dom_days(bits[2]),
        bits[3],
        dow_days(dow, 0),
        rule,
    );
    verdict.finish(Parsed {
        fields: f,
        wildcard: star(0) || star(1),
    })
}

// ------------------------------------------------- Quartz and EventBridge

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Second,
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
    Year,
}

struct QuartzField {
    kind: Kind,
    min: u64,
    max: u64,
    names: &'static [&'static str],
}

const fn qf(kind: Kind, min: u64, max: u64, names: &'static [&'static str]) -> QuartzField {
    QuartzField {
        kind,
        min,
        max,
        names,
    }
}

const Q_SECOND: QuartzField = qf(Kind::Second, 0, 59, &[]);
const Q_MINUTE: QuartzField = qf(Kind::Minute, 0, 59, &[]);
const Q_HOUR: QuartzField = qf(Kind::Hour, 0, 23, &[]);
const Q_DOM: QuartzField = qf(Kind::DayOfMonth, 1, 31, &[]);
const Q_MONTH: QuartzField = qf(Kind::Month, 1, 12, &MONTHS);
const Q_DOW: QuartzField = qf(Kind::DayOfWeek, 1, 7, &WEEKDAYS);
const Q_YEAR: QuartzField = qf(Kind::Year, FIRST_YEAR as u64, LAST_YEAR as u64, &[]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    Quartz,
    EventBridge,
}

/// Value bits. Years are stored as offsets from 1970.
#[derive(Default)]
struct Values([u64; 4]);
impl Values {
    fn set(&mut self, f: &QuartzField, v: u64) {
        let i = if f.kind == Kind::Year { v - f.min } else { v };
        self.0[(i / 64) as usize] |= 1 << (i % 64);
    }
}

/// A token that uses `L`, `W` or `#` as an operator.
fn special_marker(t: &str) -> bool {
    t.starts_with('L') || t.ends_with('L') || t.ends_with('W') || t.contains('#')
}

/// One number or name. `Ok(None)` marks an unsupported token.
fn quartz_value(
    t: &str,
    f: &QuartzField,
    flavor: Flavor,
    verdict: &mut Verdict,
) -> Result<Option<u64>, Error> {
    if digits(t) {
        let v = number(t);
        if (f.min..=f.max).contains(&v) {
            return Ok(Some(v));
        }
        if f.kind == Kind::Year && flavor == Flavor::Quartz {
            verdict.unsupported(Reason::CronYearRange);
            return Ok(None);
        }
        return invalid(Reason::CronValueRange);
    }
    if !f.names.is_empty() && t.bytes().all(|b| b.is_ascii_alphabetic()) {
        if let Some(i) = name_index(f.names, t) {
            return Ok(Some(i + f.min));
        }
        // Quartz reads only the first three letters; EventBridge does not
        // document longer words.
        if t.len() > 3 && name_index(f.names, &t[..3]).is_some() {
            verdict.unsupported(Reason::CronLongName);
            return Ok(None);
        }
    }
    if special_marker(t) {
        verdict.unsupported(Reason::CronSpecialForm);
        return Ok(None);
    }
    invalid(Reason::CronToken)
}

/// Largest step after `*` or a single value in Quartz.
fn step_limit(f: &QuartzField) -> u64 {
    f.max
}

/// A general item list.
fn quartz_list(
    text: &str,
    f: &QuartzField,
    flavor: Flavor,
    verdict: &mut Verdict,
) -> Result<Values, Error> {
    let mut out = Values::default();
    let modulus = f.max - f.min + 1;
    for item in text.split(',') {
        if item.is_empty() {
            return invalid(Reason::CronEmptyItem);
        }
        if item.contains('?') {
            return invalid(Reason::CronQuestionMark);
        }
        let (range, step) = match item.split_once('/') {
            Some((r, s)) => (r, Some(s)),
            None => (item, None),
        };
        if step.is_some() && f.kind == Kind::DayOfWeek && flavor == Flavor::EventBridge {
            return invalid(Reason::CronWeekdayStep);
        }
        // A special form is Unsupported, but an Invalid operand beside it
        // still decides the result, so the operands are checked first.
        let mut special_step = false;
        let step = match step {
            None => None,
            Some(s) if digits(s) => Some(number(s)),
            Some(s) if special_marker(s) && !s.contains('/') => {
                verdict.unsupported(Reason::CronSpecialForm);
                special_step = true;
                None
            }
            Some(_) => return invalid(Reason::CronStep),
        };
        let star = range == "*";
        let single = !star && !range.contains('-');
        let (a, b) = if star {
            (f.min, f.max)
        } else {
            let mut parts = range.split('-');
            let a = parts.next().unwrap_or("");
            let b = parts.next();
            if parts.next().is_some() {
                if special_marker(range) {
                    verdict.unsupported(Reason::CronSpecialForm);
                    for operand in range.split('-') {
                        quartz_value(operand, f, flavor, verdict)?;
                    }
                    continue;
                }
                return invalid(Reason::CronRange);
            }
            if flavor == Flavor::Quartz {
                let named = name_index(f.names, a).is_some();
                if let Some(end) = b {
                    if (named && digits(end)) || (digits(a) && name_index(f.names, end).is_some()) {
                        return invalid(Reason::CronMixedRange);
                    }
                }
                if named && step.is_some() {
                    // Quartz silently ignores the step on a name or named range.
                    verdict.unsupported(Reason::CronStepOnName);
                }
            }
            let a = quartz_value(a, f, flavor, verdict)?;
            let b = match b {
                Some(b) => quartz_value(b, f, flavor, verdict)?,
                None => a,
            };
            match (a, b) {
                (Some(a), Some(b)) => (a, b),
                _ => continue,
            }
        };
        if special_step {
            if f.kind == Kind::Year && flavor == Flavor::Quartz && a > b {
                return invalid(Reason::CronDescendingYears);
            }
            continue;
        }
        let n = match (flavor, step) {
            (_, None) => 1,
            (Flavor::EventBridge, Some(n)) if n == 0 || n > f.max => {
                verdict.unsupported(Reason::CronStep);
                continue;
            }
            (Flavor::Quartz, Some(0)) if f.kind == Kind::Year || !(star || single) => {
                verdict.unsupported(Reason::CronZeroStep);
                continue;
            }
            (Flavor::Quartz, Some(n))
                if (star || single) && f.kind != Kind::Year && n > step_limit(f) =>
            {
                return invalid(Reason::CronStepTooLarge);
            }
            (_, Some(n)) => n,
        };
        if n == 0 {
            // Quartz reads `*/0` as `*` and `a/0` as `a`.
            if star {
                (f.min..=f.max).for_each(|v| out.set(f, v));
            } else {
                out.set(f, a);
            }
            continue;
        }
        // `a/n` means `a-max/n`.
        let b = if single && step.is_some() { f.max } else { b };
        if a <= b {
            let mut v = a;
            while v <= b {
                out.set(f, v);
                v = v.saturating_add(n);
            }
            continue;
        }
        if f.kind == Kind::Year && flavor == Flavor::Quartz {
            return invalid(Reason::CronDescendingYears);
        }
        let wraps = match flavor {
            Flavor::Quartz => true,
            Flavor::EventBridge => f.kind == Kind::Hour,
        };
        if !wraps {
            verdict.unsupported(Reason::CronWrappingRange);
            continue;
        }
        if step.is_some() {
            verdict.unsupported(Reason::CronStepOnWrap);
            continue;
        }
        // a, a+1, … modulo the field size, through b.
        for v in a..=b + modulus {
            out.set(f, (v - f.min) % modulus + f.min);
        }
    }
    Ok(out)
}

/// Day-of-month special forms as the whole field.
fn quartz_dom(text: &str, flavor: Flavor, verdict: &mut Verdict) -> Result<Option<Dom>, Error> {
    let none = Dom::default();
    if text == "L" {
        return Ok(Some(Dom {
            last: Some(0),
            ..none
        }));
    }
    if text == "LW" {
        if flavor == Flavor::EventBridge {
            verdict.unsupported(Reason::CronLastWeekday);
            return Ok(Some(none));
        }
        return Ok(Some(Dom {
            last_weekday: true,
            ..none
        }));
    }
    if let Some(n) = text.strip_prefix("L-").filter(|n| digits(n)) {
        if flavor == Flavor::EventBridge {
            verdict.unsupported(Reason::CronLastOffset);
            return Ok(Some(none));
        }
        return match number(n) {
            v @ 1..=27 => Ok(Some(Dom {
                last: Some(v as u8),
                ..none
            })),
            0 | 28..=30 => {
                verdict.unsupported(Reason::CronLastOffsetSmall);
                Ok(Some(none))
            }
            _ => invalid(Reason::CronLastOffsetLarge),
        };
    }
    if let Some(n) = text.strip_suffix('W') {
        if digits(n) {
            return match number(n) {
                v @ 1..=28 => Ok(Some(Dom {
                    nearest: Some(v as u8),
                    ..none
                })),
                0 => invalid(Reason::CronNearestDay),
                29..=31 => {
                    verdict.unsupported(Reason::CronNearestLarge);
                    Ok(Some(none))
                }
                _ if flavor == Flavor::EventBridge => {
                    verdict.unsupported(Reason::CronNearestLarge);
                    Ok(Some(none))
                }
                _ => invalid(Reason::CronNearestDay),
            };
        }
    }
    Ok(None)
}

/// Whether `t` is a single number or word, the operand of `nL` or `n#k`.
fn operand(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric()) && !t.contains('L')
}

/// The weekday of `nL` or `n#k`, as 0 = Sunday.
fn quartz_weekday(t: &str, flavor: Flavor, verdict: &mut Verdict) -> Result<Option<u8>, Error> {
    Ok(quartz_value(t, &Q_DOW, flavor, verdict)?.map(|v| (v - 1) as u8))
}

/// Day-of-week special forms as the whole field.
fn quartz_dow(text: &str, flavor: Flavor, verdict: &mut Verdict) -> Result<Option<Dow>, Error> {
    let none = Dow::default();
    if text == "L" {
        return Ok(Some(Dow {
            days: 1 << 6,
            ..none
        }));
    }
    // Anything else that uses `L` or `#` is read as a list, so that every
    // item is checked and an invalid item decides the result.
    if let Some((n, k)) = text
        .split_once('#')
        .filter(|(n, k)| operand(n) && digits(k))
    {
        let n = quartz_weekday(n, flavor, verdict)?;
        let k = number(k);
        if !(1..=5).contains(&k) {
            return invalid(Reason::CronNthWeekday);
        }
        return Ok(Some(Dow {
            nth: n.map(|n| (n, k as u8)),
            ..none
        }));
    }
    if let Some(n) = text.strip_suffix('L').filter(|n| operand(n)) {
        let n = quartz_weekday(n, flavor, verdict)?;
        return Ok(Some(Dow { last: n, ..none }));
    }
    Ok(None)
}

fn quartz_like(text: &str, flavor: Flavor) -> Result<Parsed, Error> {
    let allowed = |b: u8| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'*' | b'?' | b',' | b'-' | b'/' | b'#' | b' ' | b'\t')
    };
    if !text.bytes().all(allowed) {
        return invalid(Reason::CronCharacter);
    }
    let fs = blank_fields(text);
    let mut verdict = Verdict::default();
    let specs: &[&QuartzField] = match flavor {
        Flavor::Quartz => {
            if fs.len() < 6 {
                return invalid(Reason::CronSixOrSevenFields);
            }
            if fs.len() > 7 {
                verdict.unsupported(Reason::CronExtraFields);
            }
            &[
                &Q_SECOND, &Q_MINUTE, &Q_HOUR, &Q_DOM, &Q_MONTH, &Q_DOW, &Q_YEAR,
            ]
        }
        Flavor::EventBridge => {
            if fs.len() != 6 {
                return invalid(Reason::CronSixFields);
            }
            &[&Q_MINUTE, &Q_HOUR, &Q_DOM, &Q_MONTH, &Q_DOW, &Q_YEAR]
        }
    };
    let mut clock = [1u64; 3];
    let mut dom = Dom::default();
    let mut dow = Dow::default();
    let mut months = 0u64;
    // Quartz never fires outside 1970-2199; see docs/cron.md.
    let mut years = Values::default();
    (Q_YEAR.min..=Q_YEAR.max).for_each(|v| years.set(&Q_YEAR, v));
    let (mut dom_q, mut dow_q) = (false, false);
    for (f, t) in specs.iter().zip(fs.iter()) {
        match f.kind {
            Kind::DayOfMonth if *t == "?" => dom_q = true,
            Kind::DayOfWeek if *t == "?" => dow_q = true,
            Kind::DayOfMonth => {
                dom = match quartz_dom(t, flavor, &mut verdict)? {
                    Some(d) => d,
                    None => dom_days(quartz_list(t, f, flavor, &mut verdict)?.0[0]),
                }
            }
            Kind::DayOfWeek => {
                dow = match quartz_dow(t, flavor, &mut verdict)? {
                    Some(d) => d,
                    None => dow_days(quartz_list(t, f, flavor, &mut verdict)?.0[0], 1),
                }
            }
            Kind::Month => months = quartz_list(t, f, flavor, &mut verdict)?.0[0],
            Kind::Year => years = quartz_list(t, f, flavor, &mut verdict)?,
            Kind::Second => clock[0] = quartz_list(t, f, flavor, &mut verdict)?.0[0],
            Kind::Minute => clock[1] = quartz_list(t, f, flavor, &mut verdict)?.0[0],
            Kind::Hour => clock[2] = quartz_list(t, f, flavor, &mut verdict)?.0[0],
        }
    }
    match (dom_q, dow_q) {
        (false, false) => return invalid(Reason::CronOneQuestionMark),
        (true, true) if flavor == Flavor::Quartz => return invalid(Reason::CronBothQuestionMarks),
        (true, true) => verdict.unsupported(Reason::CronBothQuestionMarks),
        (true, false) => dom = dom_days(ALL_DAYS),
        (false, true) => dow.days = ALL_WEEKDAYS,
    }
    let mut f = fields(clock, dom, months, dow, DayRule::All);
    f.years = Some(years.0);
    verdict.finish(Parsed {
        fields: f,
        wildcard: false,
    })
}

fn quartz(text: &str) -> Result<Parsed, Error> {
    quartz_like(&text.to_ascii_uppercase(), Flavor::Quartz)
}

fn eventbridge(text: &str) -> Result<Parsed, Error> {
    let text = text.trim_matches([' ', '\t']);
    let inner = match text.strip_prefix("cron(") {
        Some(rest) => match rest.strip_suffix(')') {
            Some(inner) => inner,
            None => return invalid(Reason::CronParenthesis),
        },
        None => text,
    };
    if inner.bytes().any(|b| b.is_ascii_lowercase()) {
        // The guide spells every letter in uppercase.
        return match quartz_like(&inner.to_ascii_uppercase(), Flavor::EventBridge) {
            Err(Error::Invalid(why)) => Err(Error::Invalid(why)),
            _ => Err(Error::Unsupported(Reason::CronLowercase)),
        };
    }
    quartz_like(inner, Flavor::EventBridge)
}

// ------------------------------------------------------------ Kubernetes

/// Go's `strconv.Atoi` as `getRange` can reach it: an optional `+`, then
/// ASCII digits, at most 2^63 - 1.
fn go_int(s: &str) -> Result<u64, Error> {
    let d = s.strip_prefix('+').unwrap_or(s);
    if !digits(d) {
        return invalid(Reason::CronNumber);
    }
    let v = number(d);
    if v > i64::MAX as u64 {
        return invalid(Reason::CronNumberRange);
    }
    Ok(v)
}

/// Field bits and whether any item is starred.
fn robfig_field(
    text: &str,
    (min, max): (u64, u64),
    names: &[&str],
    base: u64,
    verdict: &mut Verdict,
) -> Result<(u64, bool), Error> {
    let value = |s: &str| match name_index(names, s) {
        Some(i) => Ok(i + base),
        None => go_int(s),
    };
    let mut bits = 0;
    let mut star = false;
    let mut any = false;
    for item in text.split(',').filter(|i| !i.is_empty()) {
        any = true;
        let parts: Vec<&str> = item.split('/').collect();
        let ends: Vec<&str> = parts[0].split('-').collect();
        let single = ends.len() == 1;
        let mut starred = false;
        let (start, mut end) = if ends[0] == "*" || ends[0] == "?" {
            starred = true;
            if !single {
                // robfig ignores the rest of the range.
                verdict.unsupported(Reason::CronStarRange);
            }
            (min, max)
        } else {
            let a = value(ends[0])?;
            let b = match ends.len() {
                1 => a,
                2 => value(ends[1])?,
                _ => return invalid(Reason::CronHyphens),
            };
            (a, b)
        };
        let step = match parts.len() {
            1 => 1,
            2 => {
                let n = go_int(parts[1])?;
                if single {
                    end = max;
                }
                if n > 1 {
                    starred = false;
                }
                n
            }
            _ => return invalid(Reason::CronSlashes),
        };
        if start < min || end > max || start > end || step == 0 {
            return invalid(Reason::CronRange);
        }
        bits |= span(start, end, step);
        star |= starred;
    }
    if !any {
        verdict.unsupported(Reason::CronNoItems);
    }
    Ok((bits, star))
}

fn kubernetes(text: &str) -> Result<Parsed, Error> {
    if text.contains("TZ") {
        return invalid(Reason::CronZoneInSchedule);
    }
    if text.starts_with('@') {
        if text.starts_with("@every ") {
            return Err(Error::Unsupported(Reason::CronEvery));
        }
        return match named_schedule(text) {
            Some(fields) => Ok(Parsed {
                fields,
                wildcard: false,
            }),
            None => invalid(Reason::CronDescriptor),
        };
    }
    let fs: Vec<&str> = text.split_whitespace().collect();
    if fs.len() != 5 {
        return invalid(Reason::CronFiveFields);
    }
    let mut verdict = Verdict::default();
    let (minutes, _) = robfig_field(fs[0], (0, 59), &[], 0, &mut verdict)?;
    let (hours, _) = robfig_field(fs[1], (0, 23), &[], 0, &mut verdict)?;
    let (dom, dom_star) = robfig_field(fs[2], (1, 31), &[], 0, &mut verdict)?;
    let (months, _) = robfig_field(fs[3], (1, 12), &MONTHS, 1, &mut verdict)?;
    let (dow, dow_star) = robfig_field(fs[4], (0, 6), &WEEKDAYS, 0, &mut verdict)?;
    let rule = if dom_star || dow_star {
        DayRule::All
    } else {
        DayRule::Either
    };
    let f = fields(
        [1, minutes, hours],
        dom_days(dom),
        months,
        dow_days(dow, 0),
        rule,
    );
    verdict.finish(Parsed {
        fields: f,
        wildcard: false,
    })
}
