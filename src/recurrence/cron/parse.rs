//! Dialect grammars. Each parser lowers its input to the shared `Fields`.
//! An `Invalid` part wins over an `Unsupported` part. See docs/cron.md.
use super::super::{Error, Reason};
use super::fields::{DayRule, Dom, Dow, Fields, FIRST_YEAR, LAST_YEAR};
use super::Dialect;
use alloc::vec::Vec;
use core::ops::Range;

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
    fn finish<T>(self, parsed: T) -> Result<T, Error> {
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

fn check_length(text: &str) -> Result<(), Error> {
    if text.len() > 1024 {
        return Err(Error::InputLimit);
    }
    Ok(())
}

pub(super) fn parse(dialect: Dialect, text: &str) -> Result<Parsed, Error> {
    check_length(text)?;
    match dialect {
        Dialect::Posix2017 => posix(text),
        Dialect::Vixie => vixie(text),
        Dialect::Quartz => quartz(text),
        Dialect::EventBridge => eventbridge(text),
        Dialect::Kubernetes => kubernetes(text),
        Dialect::Temporal => match temporal(text)? {
            Temporal::Fields { fields, .. } => Ok(Parsed {
                fields,
                wildcard: false,
            }),
            Temporal::Every { .. } => Err(Error::Unsupported(Reason::CronEvery)),
        },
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

/// `L`, `W`, `LW`, or `nL` or `nW` with digits or a weekday name as `n`.
/// The number is not checked.
fn special_token(t: &str) -> bool {
    matches!(t, "L" | "W" | "LW")
        || t.strip_suffix(['L', 'W'])
            .is_some_and(|n| digits(n) || name_index(&WEEKDAYS, n).is_some())
}

/// A word that Quartz would read as the name in its first three letters.
/// EventBridge does not document longer words.
fn long_name(t: &str, names: &[&str]) -> bool {
    t.len() > 3
        && t.bytes().all(|b| b.is_ascii_alphabetic())
        && name_index(names, &t[..3]).is_some()
}

/// The text between `,`, `/` and `-` in the range part of an item.
#[derive(Clone, Copy)]
enum Operand {
    Number(u64),
    Name(u64),
    Unsupported,
}
impl Operand {
    fn value(self) -> Option<u64> {
        match self {
            Operand::Number(v) | Operand::Name(v) => Some(v),
            Operand::Unsupported => None,
        }
    }
}

fn quartz_operand(
    t: &str,
    f: &QuartzField,
    flavor: Flavor,
    verdict: &mut Verdict,
) -> Result<Operand, Error> {
    let why = if t.contains('#') || special_token(t) {
        Reason::CronSpecialForm
    } else if digits(t) {
        let v = number(t);
        if (f.min..=f.max).contains(&v) {
            return Ok(Operand::Number(v));
        }
        if f.kind != Kind::Year {
            return invalid(Reason::CronValueRange);
        }
        if flavor == Flavor::EventBridge {
            return invalid(Reason::CronYearRange);
        }
        Reason::CronYearRange
    } else if let Some(i) = name_index(f.names, t) {
        return Ok(Operand::Name(i + f.min));
    } else if long_name(t, f.names) {
        Reason::CronLongName
    } else {
        // Also a missing operand, and `*` joined to other text.
        return invalid(Reason::CronToken);
    };
    verdict.unsupported(why);
    Ok(Operand::Unsupported)
}

/// The step of an item, or `None` if unsupported.
fn quartz_step(t: &str, verdict: &mut Verdict) -> Result<Option<u64>, Error> {
    if digits(t) {
        return Ok(Some(number(t)));
    }
    // A step is one operand, so a range is not a step.
    if !t.contains('-') && (t.contains('#') || special_token(t)) {
        verdict.unsupported(Reason::CronSpecialForm);
        return Ok(None);
    }
    invalid(Reason::CronStep)
}

/// The part of an item before its step.
enum QuartzRange {
    All,
    One(Operand),
    Ends(Operand, Operand),
    /// More than two ends, one of them a special form.
    Unsupported,
}

fn quartz_range(
    text: &str,
    f: &QuartzField,
    flavor: Flavor,
    verdict: &mut Verdict,
) -> Result<QuartzRange, Error> {
    if text == "*" {
        return Ok(QuartzRange::All);
    }
    let ends: Vec<&str> = text.split('-').collect();
    if ends.len() > 2 && !ends.iter().any(|t| t.contains('#') || special_token(t)) {
        return invalid(Reason::CronRange);
    }
    let mut operands = Vec::with_capacity(ends.len());
    for t in &ends {
        operands.push(quartz_operand(t, f, flavor, verdict)?);
    }
    let (a, b) = match operands[..] {
        [a] => return Ok(QuartzRange::One(a)),
        [a, b] => (a, b),
        _ => return Ok(QuartzRange::Unsupported),
    };
    if flavor == Flavor::Quartz {
        if matches!(
            (a, b),
            (Operand::Number(_), Operand::Name(_)) | (Operand::Name(_), Operand::Number(_))
        ) {
            return invalid(Reason::CronMixedRange);
        }
        // Years outside the field are unsupported, but still have an order.
        if f.kind == Kind::Year && digits(ends[0]) && digits(ends[1]) && above(ends[0], ends[1]) {
            return invalid(Reason::CronDescendingYears);
        }
    }
    Ok(QuartzRange::Ends(a, b))
}

/// `a > b` for ASCII digits of any length.
fn above(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    (a.len(), a) > (b.len(), b)
}

/// One item of a list. Every operand is checked before the item is found
/// unsupported, because an invalid one decides the result.
fn quartz_item(
    item: &str,
    f: &QuartzField,
    flavor: Flavor,
    verdict: &mut Verdict,
    out: &mut Values,
) -> Result<(), Error> {
    if item.is_empty() {
        return invalid(Reason::CronEmptyItem);
    }
    // The text of an operand with `#` is not checked, so `?` may be there.
    if item
        .split(['/', '-'])
        .any(|t| t.contains('?') && !t.contains('#'))
    {
        return invalid(Reason::CronQuestionMark);
    }
    let (range, step) = match item.split_once('/') {
        Some((r, s)) => (r, Some(s)),
        None => (item, None),
    };
    if step.is_some_and(|s| s.contains('/')) {
        return invalid(Reason::CronSlashes);
    }
    if step.is_some() && f.kind == Kind::DayOfWeek && flavor == Flavor::EventBridge {
        return invalid(Reason::CronWeekdayStep);
    }
    let range = quartz_range(range, f, flavor, verdict)?;
    let stepped = step.is_some();
    let step = match step {
        Some(s) => quartz_step(s, verdict)?,
        None => Some(1),
    };
    if stepped
        && flavor == Flavor::Quartz
        && matches!(
            range,
            QuartzRange::One(Operand::Name(_)) | QuartzRange::Ends(Operand::Name(_), _)
        )
    {
        // Quartz silently ignores the step on a name or named range.
        verdict.unsupported(Reason::CronStepOnName);
    }
    let ranged = matches!(range, QuartzRange::Ends(..));
    let ends = match range {
        QuartzRange::All => Some((f.min, f.max)),
        // `a/n` means `a-max/n`, and in Quartz `a/0` means `a`.
        QuartzRange::One(a) => a
            .value()
            .map(|a| (a, if stepped && step != Some(0) { f.max } else { a })),
        QuartzRange::Ends(a, b) => a.value().zip(b.value()),
        QuartzRange::Unsupported => None,
    };
    let (Some((a, b)), Some(step)) = (ends, step) else {
        return Ok(());
    };
    match flavor {
        Flavor::EventBridge if step == 0 || step > f.max => {
            verdict.unsupported(Reason::CronStep);
            return Ok(());
        }
        Flavor::Quartz if step == 0 && (ranged || f.kind == Kind::Year) => {
            verdict.unsupported(Reason::CronZeroStep);
            return Ok(());
        }
        Flavor::Quartz if step > f.max && !ranged && f.kind != Kind::Year => {
            return invalid(Reason::CronStepTooLarge);
        }
        _ => {}
    }
    if a <= b {
        // Quartz reads `*/0` as `*`.
        let step = step.max(1);
        let mut v = a;
        while v <= b {
            out.set(f, v);
            v = v.saturating_add(step);
        }
        return Ok(());
    }
    if flavor == Flavor::EventBridge && f.kind != Kind::Hour {
        verdict.unsupported(Reason::CronWrappingRange);
        return Ok(());
    }
    if stepped {
        verdict.unsupported(Reason::CronStepOnWrap);
        return Ok(());
    }
    // a, a+1, … modulo the field size, through b.
    let modulus = f.max - f.min + 1;
    for v in a..=b + modulus {
        out.set(f, (v - f.min) % modulus + f.min);
    }
    Ok(())
}

/// A general item list.
fn quartz_list(
    text: &str,
    f: &QuartzField,
    flavor: Flavor,
    verdict: &mut Verdict,
) -> Result<Values, Error> {
    let mut out = Values::default();
    for item in text.split(',') {
        quartz_item(item, f, flavor, verdict, &mut out)?;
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

/// The weekday of `nL` or `n#k`, as 0 = Sunday.
fn quartz_weekday(t: &str, flavor: Flavor, verdict: &mut Verdict) -> Result<Option<u8>, Error> {
    let n = quartz_operand(t, &Q_DOW, flavor, verdict)?;
    Ok(n.value().map(|v| (v - 1) as u8))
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
    let run = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric());
    if let Some((n, k)) = text
        .split_once('#')
        .filter(|(n, k)| run(n) && !special_token(n) && digits(k))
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
    if let Some(n) = text.strip_suffix('L').filter(|_| special_token(text)) {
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

// ------------------------------------------------------------- Temporal

/// A Temporal `cron_string`. Ranges are byte ranges of the input.
#[derive(Debug)]
pub(super) enum Temporal {
    Fields {
        fields: Fields,
        zone: Option<Range<usize>>,
        comment: Range<usize>,
    },
    /// `@every`: a period and a phase below it, in whole seconds.
    Every {
        every: u64,
        phase: u64,
        comment: Range<usize>,
    },
}

const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const WEEKDAY_NAMES: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
const MAX_COMMENT: usize = 200;
const SECOND_NS: u128 = 1_000_000_000;

/// A field of a Temporal cron string.
struct Slot {
    min: u64,
    max: u64,
    /// Names, the least prefix length, and the value of the first name.
    names: Option<(&'static [&'static str], usize, u64)>,
}

/// Go's `strconv.Atoi` for a value that cannot be negative: digits with an
/// optional `+`. Saturates.
fn plus_number(s: &str) -> Option<u64> {
    let d = s.strip_prefix('+').unwrap_or(s);
    digits(d).then(|| number(d))
}

/// The value of a name prefix. The server lower-cases with Unicode rules,
/// under which U+0130 becomes `i`.
fn temporal_name(s: &str, slot: &Slot, verdict: &mut Verdict) -> Option<u64> {
    let (names, least, first) = slot.names?;
    if s.len() < least {
        return None;
    }
    let lower = |c: char| {
        if c == '\u{130}' {
            'i'
        } else {
            c.to_ascii_lowercase()
        }
    };
    let i = names.iter().position(|name| {
        let mut letters = name.chars();
        s.chars().all(|c| letters.next() == Some(lower(c)))
    })?;
    if !s.is_ascii() {
        verdict.unsupported(Reason::CronDottedI);
    }
    Some(i as u64 + first)
}

fn temporal_value(s: &str, min: u64, slot: &Slot, verdict: &mut Verdict) -> Result<u64, Error> {
    let v = match temporal_name(s, slot, verdict) {
        Some(v) => v,
        None => plus_number(s).ok_or(Error::Invalid(Reason::CronToken))?,
    };
    if !(min..=slot.max).contains(&v) {
        return invalid(Reason::CronValueRange);
    }
    Ok(v)
}

/// Calls `add` for every value of the field, before weekday 7 is folded.
fn temporal_field(
    text: &str,
    slot: &Slot,
    verdict: &mut Verdict,
    mut add: impl FnMut(u64),
) -> Result<(), Error> {
    for item in text.split(',') {
        let (body, step) = match item.split_once('/') {
            None => (item, None),
            Some((_, s)) if s.contains('/') => return invalid(Reason::CronSlashes),
            Some((body, s)) => match plus_number(s) {
                Some(n) if (1..=i64::MAX as u64).contains(&n) => (body, Some(n)),
                _ => return invalid(Reason::CronStep),
            },
        };
        let (lo, hi) = if body == "*" {
            (slot.min, slot.max)
        } else if let Some((a, b)) = body.split_once('-') {
            let a = temporal_value(a, slot.min, slot, verdict)?;
            (a, temporal_value(b, a, slot, verdict)?)
        } else {
            let a = temporal_value(body, slot.min, slot, verdict)?;
            (a, if step.is_some() { slot.max } else { a })
        };
        let step = step.unwrap_or(1);
        let mut v = lo;
        while v <= hi {
            add(v);
            v = v.saturating_add(step);
        }
    }
    Ok(())
}

/// Nanoseconds of a duration, or `None` when a component has a fraction.
fn temporal_duration(text: &str) -> Result<Option<u128>, Error> {
    let (negative, s) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if s == "0" {
        return Ok(Some(0));
    }
    if s.is_empty() {
        return invalid(Reason::CronDuration);
    }
    let is_number = |c: char| c == '.' || c.is_ascii_digit();
    let mut total: u128 = 0;
    let mut fraction = false;
    let mut rest = s;
    while !rest.is_empty() {
        let end = rest.find(|c| !is_number(c)).unwrap_or(rest.len());
        let (num, tail) = rest.split_at(end);
        let (whole, part) = match num.split_once('.') {
            Some((w, p)) => (w, Some(p)),
            None => (num, None),
        };
        let part_ok = part.is_none_or(|p| p.bytes().all(|b| b.is_ascii_digit()));
        if !whole.bytes().all(|b| b.is_ascii_digit())
            || !part_ok
            || whole.len() + part.map_or(0, str::len) == 0
        {
            return invalid(Reason::CronDuration);
        }
        fraction |= part.is_some();
        let end = tail.find(is_number).unwrap_or(tail.len());
        let (unit, tail) = tail.split_at(end);
        let ns: u128 = match unit {
            "ns" => 1,
            "us" | "\u{b5}s" | "\u{3bc}s" => 1_000,
            "ms" => 1_000_000,
            "s" => SECOND_NS,
            "m" => 60 * SECOND_NS,
            "h" => 3_600 * SECOND_NS,
            "d" => 86_400 * SECOND_NS,
            _ => return invalid(Reason::CronDurationUnit),
        };
        total = total.saturating_add(u128::from(number(whole)).saturating_mul(ns));
        rest = tail;
    }
    if fraction {
        return Ok(None);
    }
    if total > i64::MAX as u128 || (negative && total != 0) {
        return invalid(Reason::CronDurationRange);
    }
    Ok(Some(total))
}

/// `@every interval[/phase]`, as a period and phase in whole seconds.
fn temporal_every(text: &str, verdict: &mut Verdict) -> Result<(u64, u64), Error> {
    let Some((word, rest)) = text.split_once(' ') else {
        return invalid(Reason::CronEveryInterval);
    };
    if word != "@every" {
        verdict.unsupported(Reason::CronEveryWord);
    }
    let (interval, phase) = rest.split_once('/').unwrap_or((rest, ""));
    let interval = temporal_duration(interval)?;
    let phase = if phase.is_empty() {
        Some(0)
    } else {
        temporal_duration(phase)?
    };
    let (Some(interval), Some(phase)) = (interval, phase) else {
        verdict.unsupported(Reason::CronFractionalDuration);
        return Ok((1, 0));
    };
    if interval < SECOND_NS {
        return invalid(Reason::CronShortInterval);
    }
    if phase >= interval {
        return invalid(Reason::CronIntervalPhase);
    }
    let every = (interval / SECOND_NS) as u64;
    Ok((every, (phase / SECOND_NS) as u64 % every))
}

pub(super) fn temporal(text: &str) -> Result<Temporal, Error> {
    check_length(text)?;
    let offset = |part: &str| part.as_ptr() as usize - text.as_ptr() as usize;
    let mut verdict = Verdict::default();
    let mut rest = text.trim();
    let mut zone = None;
    let prefixed = rest.starts_with("TZ=") || rest.starts_with("CRON_TZ=");
    if prefixed {
        let Some((prefix, tail)) = rest.split_once(' ') else {
            return invalid(Reason::CronZonePrefix);
        };
        let name = prefix.split_once('=').map_or("", |(_, name)| name);
        if name.is_empty() {
            verdict.unsupported(Reason::CronEmptyZone);
        } else {
            zone = Some(offset(name)..offset(name) + name.len());
        }
        rest = tail;
    }
    let (body, comment) = match rest.split_once('#') {
        Some((body, comment)) => {
            let comment = comment.trim();
            (body, offset(comment)..offset(comment) + comment.len())
        }
        None => (rest, 0..0),
    };
    let body = body.trim();
    if body.starts_with("@every") {
        if prefixed {
            verdict.unsupported(Reason::CronZoneOnEvery);
        }
        let (every, phase) = temporal_every(body, &mut verdict)?;
        return verdict.finish(Temporal::Every {
            every,
            phase,
            comment,
        });
    }
    let body = match body {
        "@yearly" | "@annually" => "0 0 1 1 *",
        "@monthly" => "0 0 1 * *",
        "@weekly" => "0 0 * * 0",
        "@daily" | "@midnight" => "0 0 * * *",
        "@hourly" => "0 * * * *",
        _ => body,
    };
    let mut tokens = [""; 7];
    let mut n = 0;
    for token in body.split_whitespace() {
        if n == tokens.len() {
            return invalid(Reason::CronFiveToSevenFields);
        }
        tokens[n] = token;
        n += 1;
    }
    // Second, minute, hour, day of month, month, day of week, year.
    let texts: [&str; 7] = match n {
        5 | 6 => {
            let t = &tokens;
            let year = if n == 6 { t[5] } else { "*" };
            ["0", t[0], t[1], t[2], t[3], t[4], year]
        }
        7 => tokens,
        _ => return invalid(Reason::CronFiveToSevenFields),
    };
    let plain = |min, max| Slot {
        min,
        max,
        names: None,
    };
    let slots = [
        plain(0, 59),
        plain(0, 59),
        plain(0, 23),
        plain(1, 31),
        Slot {
            min: 1,
            max: 12,
            names: Some((&MONTH_NAMES, 3, 1)),
        },
        Slot {
            min: 0,
            max: 7,
            names: Some((&WEEKDAY_NAMES, 2, 0)),
        },
    ];
    let mut bits = [0u64; 6];
    for (i, slot) in slots.iter().enumerate() {
        // Weekday 7 is Sunday.
        let fold = |v| if i == 5 && v == 7 { 0 } else { v };
        temporal_field(texts[i], slot, &mut verdict, |v| bits[i] |= 1 << fold(v))?;
    }
    let years = if texts[6] == "*" {
        None
    } else {
        let mut years = [0u64; 4];
        let base = FIRST_YEAR as u64;
        temporal_field(texts[6], &plain(2000, 2100), &mut verdict, |v| {
            let i = (v - base) as usize;
            years[i / 64] |= 1 << (i % 64);
        })?;
        Some(years)
    };
    if comment.len() > MAX_COMMENT {
        return invalid(Reason::CronComment);
    }
    let mut f = fields(
        [bits[0], bits[1], bits[2]],
        dom_days(bits[3]),
        bits[4],
        Dow {
            days: bits[5] as u8,
            ..Dow::default()
        },
        DayRule::All,
    );
    f.years = years;
    verdict.finish(Temporal::Fields {
        fields: f,
        zone,
        comment,
    })
}
