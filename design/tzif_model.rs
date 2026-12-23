//! Independent TZif decoder: a plain reading of RFC 9636, "The Time Zone
//! Information Format (TZif)", and of the POSIX.1-2024 TZ string (Base
//! Definitions, section 8.3) that it cites.
//!
//! Written from those two texts alone, for clarity rather than speed. It
//! never calls jiff or Occura, nor any other date or time code. It is the
//! reference side of a differential check, so a disagreement is something to
//! report and not a reason to change this file.
//!
//! `decode` follows section 3: header (3.1), data block (3.2), footer (3.3).
//! For versions 2 to 4 the version 1 block is only skipped, as section 4 asks.
//! Instants are Unix seconds. That is right only for a file without
//! leap-second records, whose transition times would otherwise be UNIX leap
//! time (section 2). Leap-second records are therefore checked and then
//! refused, because they need a clock that counts leap seconds.
//!
//! Where the texts leave a choice:
//!
//! * A version octet other than NUL, '2', '3' or '4' is refused (3.1, "MUST be
//!   one of the following"). The reserved octets are ignored.
//! * Octets after the end are refused. Section 4 tells version 1 readers to
//!   ignore them, but this is not a version 1 reader, and 3.1 says that a
//!   version 1 file has nothing more.
//! * An empty TZ string leaves local time after the last transition
//!   unspecified (3.2). The type of the last transition is kept there. A type
//!   designated "-00" (unspecified local time) is returned like any other.
//! * The data block may hold a designation of any length, even empty (3.2). One
//!   with an octet other than an ASCII letter, digit, "-" or "+" is replaced
//!   by a numeric one, as section 4 recommends. The TZ string is held to its
//!   own syntax and to three to six characters (POSIX, section 4).
//! * A signed rule time, or one past hour 24, needs version 3 or higher
//!   (3.3.2). `parse_footer` knows no version and allows it.
//! * Zero-based day 365 of a common year is the day 365 days after 1 January,
//!   which is 1 January of the next year.
//! * How the rules of neighbouring years meet is described at `Footer::steps`.

/// One local time type: seconds east of UTC, DST flag, designation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub offset: i32,
    pub dst: bool,
    pub name: String,
}

/// `kind` applies from the Unix second `at` on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: i64,
    pub kind: Kind,
}

/// The date of a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Day {
    /// `Jn`, 1 to 365. 29 February is never counted.
    Julian1(i64),
    /// `n`, 0 to 365. 29 February is counted.
    Zero(i64),
    /// `Mm.w.d`. Week 5 is the last one, day 0 is Sunday.
    Weekday { month: i64, week: i64, day: i64 },
}

/// A date and the local seconds after 00:00 of that date. The time may be
/// negative or longer than a day (section 3.3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub day: Day,
    pub time: i64,
}

/// A TZ string. `dst` holds the DST type, the rule that starts it and the rule
/// that ends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footer {
    pub std: Kind,
    pub dst: Option<(Kind, Rule, Rule)>,
}

/// A decoded file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    /// 1 to 4.
    pub version: u8,
    /// Time type 0, in force before the first explicit change. With no explicit
    /// change it is in force only if there is no footer (section 3.2).
    pub initial: Kind,
    /// Every transition of the data block, in order, even one that alters
    /// nothing.
    pub explicit: Vec<Change>,
    /// None when the TZ string is empty, and in version 1.
    pub footer: Option<Footer>,
}

// ------------------------------------------------------------- calendar

// Days are counted from 1970-01-01 in the proleptic Gregorian calendar. The
// type is i128 so that no i64 instant or year can overflow.

const DAY: i128 = 86_400;

fn is_leap(year: i128) -> bool {
    year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

/// 1 January of `year`.
fn year_start(year: i128) -> i128 {
    // Whole years from 0001-01-01, which is 719162 days before 1970-01-01.
    let y = year - 1;
    365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) - 719_162
}

fn month_length(year: i128, month: i64) -> i128 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The first day of a month, 1 to 12.
fn month_start(year: i128, month: i64) -> i128 {
    year_start(year) + (1..month).map(|m| month_length(year, m)).sum::<i128>()
}

/// The year that contains a day.
fn year_of(day: i128) -> i128 {
    // No year is longer than 366 days, so this starts at or before the answer.
    // 146097 days are 400 years, which keeps the search short.
    let since_year_1 = day + 719_162;
    let cycle = since_year_1.div_euclid(146_097);
    let mut year = 400 * cycle + since_year_1.rem_euclid(146_097) / 366 + 1;
    while year_start(year + 1) <= day {
        year += 1;
    }
    year
}

/// 0 is Sunday. 1970-01-01 was a Thursday.
fn weekday(day: i128) -> i128 {
    (day + 4).rem_euclid(7)
}

// --------------------------------------------------------------- footer

impl Rule {
    /// Local seconds, counted from 1970-01-01T00:00:00 on the wall clock.
    fn local(&self, year: i128) -> i128 {
        let day = match self.day {
            // Without 29 February, day 60 is always 1 March.
            Day::Julian1(n) => {
                let skipped = i128::from(n >= 60 && is_leap(year));
                year_start(year) + i128::from(n) - 1 + skipped
            }
            Day::Zero(n) => year_start(year) + i128::from(n),
            Day::Weekday { month, week, day } => {
                let first = month_start(year, month);
                let ahead = (i128::from(day) - weekday(first)).rem_euclid(7);
                let mut found = first + ahead + 7 * (i128::from(week) - 1);
                // Only week 5 can pass the end of the month.
                while found >= first + month_length(year, month) {
                    found -= 7;
                }
                found
            }
        };
        day * DAY + i128::from(self.time)
    }
}

impl Footer {
    /// The two instants written for `year`, in order, each with whether DST is
    /// in force from it on. Empty without DST.
    ///
    /// Each rule time is in the local time in force just before it (POSIX,
    /// "in current local time"): DST starts by standard time and ends by DST.
    /// If both fall on one instant the start goes first and leaves an empty
    /// DST period: POSIX lets a year begin in DST only if the end is earlier.
    fn written(&self, year: i128) -> Vec<(i128, bool)> {
        let Some((dst, start, end)) = &self.dst else {
            return Vec::new();
        };
        let start = (start.local(year) - i128::from(self.std.offset), true);
        let end = (end.local(year) - i128::from(dst.offset), false);
        if end.0 < start.0 {
            vec![end, start]
        } else {
            vec![start, end]
        }
    }

    /// The changes that take effect, strictly increasing, from the rules of the
    /// years `first` to `last`. The first one has no predecessor to compare
    /// with, so callers ask for more years than they need.
    ///
    /// The rules of a year take over from those of the year before: a change
    /// written for the earlier year at or after the first instant of the later
    /// year is dropped. This is what section 3.3.1 needs. In
    /// "XXX3EDT4,0/0,J365/23" DST ends at the very instant at which it starts
    /// for the next year, "leaving no room for standard time", so the end is
    /// dropped and DST never stops. An end even later than that leaves no more
    /// room, so it gives DST all year too. The mirror case, a start that comes
    /// only at or after the end of the next year, leaves no room for DST.
    ///
    /// A change to what is already in force is no time change (section 2) and
    /// is dropped as well. DST all year thus has no changes at all.
    fn steps(&self, first: i128, last: i128) -> Vec<(i128, bool)> {
        let mut steps: Vec<(i128, bool)> = Vec::new();
        for year in first..=last {
            for step in self.written(year) {
                while steps.last().is_some_and(|earlier| earlier.0 >= step.0) {
                    steps.pop();
                }
                steps.push(step);
            }
        }
        steps.dedup_by_key(|step| step.1);
        steps
    }

    fn kind_if(&self, dst: bool) -> Kind {
        match &self.dst {
            Some((kind, _, _)) if dst => kind.clone(),
            _ => self.std.clone(),
        }
    }

    fn change(&self, (at, dst): (i128, bool)) -> Option<Change> {
        let at = i64::try_from(at).ok()?;
        let kind = self.kind_if(dst);
        Some(Change { at, kind })
    }

    /// The two changes (or none) whose rules are written for one proleptic
    /// Gregorian year, ordered by instant. They are listed as written, also
    /// when a neighbouring year overrides one of them: for DST all year this
    /// is a start and an end, though neither has an effect. An instant that
    /// does not fit an i64 is left out.
    pub fn year(&self, year: i64) -> Vec<Change> {
        let written = self.written(i128::from(year));
        written.into_iter().filter_map(|s| self.change(s)).collect()
    }

    /// The kind in force at an instant, by the footer alone.
    pub fn kind(&self, unix: i64) -> Kind {
        let unix = i128::from(unix);
        // A rule instant is less than ten days outside its year: 168 hours of
        // rule time, 26 of offset, and day 365 of a common year. Two years on
        // either side are plenty.
        let year = year_of(unix.div_euclid(DAY));
        let steps = self.steps(year - 2, year + 2);
        let current = steps.iter().rev().find(|step| step.0 <= unix);
        self.kind_if(current.is_some_and(|step| step.1))
    }

    /// The changes that take effect with `from <= at < to`.
    fn changes(&self, from: i64, to: i64) -> Vec<Change> {
        if from >= to {
            return Vec::new();
        }
        let first = year_of(i128::from(from).div_euclid(DAY)) - 2;
        let last = year_of(i128::from(to).div_euclid(DAY)) + 2;
        let steps = self.steps(first, last).into_iter();
        steps
            .filter_map(|step| self.change(step))
            .filter(|change| from <= change.at && change.at < to)
            .collect()
    }
}

/// Parses a TZ string that is not empty, with the extension of section 3.3.2:
/// `std offset [dst [offset] , start [/time] , end [/time]]`.
pub fn parse_footer(text: &str) -> Result<Footer, String> {
    parse_tz(text, true)
}

fn parse_tz(text: &str, extended: bool) -> Result<Footer, String> {
    let mut input = Text { rest: text };
    let name = input.designation()?;
    let std = Kind {
        offset: -input.offset()?,
        dst: false,
        name,
    };
    if input.rest.is_empty() {
        return Ok(Footer { std, dst: None });
    }
    let name = input.designation()?;
    let offset = match input.rest.chars().next() {
        None | Some(',') => std.offset + 3600,
        Some(_) => -input.offset()?,
    };
    let dst = Kind {
        offset,
        dst: true,
        name,
    };
    if input.rest.is_empty() {
        // POSIX leaves the dates to the implementation, so there is no answer.
        return Err("TZ string has DST but no rules".into());
    }
    input.expect(',')?;
    let start = input.rule(extended)?;
    input.expect(',')?;
    let end = input.rule(extended)?;
    if !input.rest.is_empty() {
        return Err(format!("TZ string goes on with {:?}", input.rest));
    }
    let dst = Some((dst, start, end));
    Ok(Footer { std, dst })
}

/// What is left of a TZ string.
struct Text<'a> {
    rest: &'a str,
}

impl<'a> Text<'a> {
    fn eat(&mut self, wanted: char) -> bool {
        match self.rest.strip_prefix(wanted) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, wanted: char) -> Result<(), String> {
        if self.eat(wanted) {
            Ok(())
        } else {
            Err(format!("TZ string: no {wanted:?} before {:?}", self.rest))
        }
    }

    fn take_while(&mut self, accept: fn(char) -> bool) -> &'a str {
        let end = self.rest.find(|c| !accept(c)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at(end);
        self.rest = rest;
        taken
    }

    /// Letters only, or letters, digits, "+" and "-" between "<" and ">".
    fn designation(&mut self) -> Result<String, String> {
        let name = if self.eat('<') {
            let name = self.take_while(|c| designation_octet(c as u32));
            self.expect('>')?;
            name
        } else {
            self.take_while(|c| c.is_ascii_alphabetic())
        };
        if (3..=6).contains(&name.len()) {
            Ok(name.to_string())
        } else {
            Err(format!("TZ string: bad designation {name:?}"))
        }
    }

    /// One or more decimal digits with a value up to `max`.
    fn number(&mut self, max: i64) -> Result<i64, String> {
        let digits = self.take_while(|c| c.is_ascii_digit());
        // Too many digits for an i64 are out of range too.
        let value = digits.parse::<i64>().ok();
        value
            .filter(|value| *value <= max)
            .ok_or_else(|| format!("TZ string: {digits:?} is not a number up to {max}"))
    }

    /// `hh[:mm[:ss]]` without a sign, in seconds.
    fn clock(&mut self, max_hour: i64) -> Result<i64, String> {
        let mut seconds = 3600 * self.number(max_hour)?;
        if self.eat(':') {
            seconds += 60 * self.number(59)?;
            if self.eat(':') {
                seconds += self.number(59)?;
            }
        }
        Ok(seconds)
    }

    fn signed_clock(&mut self, max_hour: i64) -> Result<i64, String> {
        if self.eat('-') {
            // The sign covers the minutes and seconds as well.
            return Ok(-self.clock(max_hour)?);
        }
        self.eat('+');
        self.clock(max_hour)
    }

    /// Seconds west of UTC, as POSIX writes them.
    fn offset(&mut self) -> Result<i32, String> {
        let seconds = self.signed_clock(24)?;
        i32::try_from(seconds).map_err(|error| error.to_string())
    }

    fn rule(&mut self, extended: bool) -> Result<Rule, String> {
        let day = if self.eat('J') {
            let n = self.number(365)?;
            Day::Julian1(at_least_one(n)?)
        } else if self.eat('M') {
            let month = at_least_one(self.number(12)?)?;
            self.expect('.')?;
            let week = at_least_one(self.number(5)?)?;
            self.expect('.')?;
            let day = self.number(6)?;
            Day::Weekday { month, week, day }
        } else {
            Day::Zero(self.number(365)?)
        };
        let time = if !self.eat('/') {
            2 * 3600
        } else if extended {
            self.signed_clock(167)?
        } else {
            self.clock(24)?
        };
        Ok(Rule { day, time })
    }
}

fn at_least_one(value: i64) -> Result<i64, String> {
    if value >= 1 {
        Ok(value)
    } else {
        Err("TZ string: day, week or month 0".into())
    }
}

/// ASCII alphanumerics, "-" and "+" (section 4, and POSIX between "<" and ">").
fn designation_octet(code: u32) -> bool {
    u8::try_from(code).is_ok_and(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'+')
}

// ------------------------------------------------------------- the file

/// The octets that have not been read yet.
struct Octets<'a> {
    rest: &'a [u8],
}

impl<'a> Octets<'a> {
    /// `count` items of `size` octets each.
    fn items(&mut self, count: u32, size: usize) -> Result<Vec<&'a [u8]>, String> {
        let length = u64::from(count) * size as u64;
        let length = usize::try_from(length).map_err(|error| error.to_string())?;
        if length > self.rest.len() {
            return Err(format!(
                "truncated: {length} octets wanted, {} left",
                self.rest.len()
            ));
        }
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        Ok(taken.chunks_exact(size).collect())
    }

    /// `count` single octets.
    fn octets(&mut self, count: u32) -> Result<Vec<u8>, String> {
        Ok(self.items(count, 1)?.concat())
    }

    fn count(&mut self) -> Result<u32, String> {
        let octets = self.octets(4)?;
        Ok(octets.iter().fold(0, |n, o| n << 8 | u32::from(*o)))
    }
}

/// A big-endian two's complement integer of up to eight octets.
fn signed(octets: &[u8]) -> i64 {
    let negative = octets.first().is_some_and(|o| *o >= 0x80);
    let filler = if negative { -1 } else { 0 };
    octets.iter().fold(filler, |n, o| n << 8 | i64::from(*o))
}

/// Section 3.1. The counts are not checked here.
struct Header {
    version: u8,
    isutcnt: u32,
    isstdcnt: u32,
    leapcnt: u32,
    timecnt: u32,
    typecnt: u32,
    charcnt: u32,
}

fn read_header(input: &mut Octets) -> Result<Header, String> {
    if input.octets(4)? != b"TZif" {
        return Err("no TZif magic".into());
    }
    let version = match input.octets(1)?[0] {
        0 => 1,
        b'2' => 2,
        b'3' => 3,
        b'4' => 4,
        other => return Err(format!("unknown version octet {other:#04x}")),
    };
    input.octets(15)?;
    Ok(Header {
        version,
        isutcnt: input.count()?,
        isstdcnt: input.count()?,
        leapcnt: input.count()?,
        timecnt: input.count()?,
        typecnt: input.count()?,
        charcnt: input.count()?,
    })
}

/// Section 3.2, checked.
#[derive(Debug)]
struct Block {
    initial: Kind,
    changes: Vec<Change>,
    /// Occurrence, in UNIX leap time, and correction.
    leaps: Vec<(i64, i64)>,
}

/// Steps over a data block, using nothing but its length.
fn skip_block(input: &mut Octets, header: &Header, time_size: usize) -> Result<(), String> {
    input.items(header.timecnt, time_size + 1)?;
    input.items(header.typecnt, 6)?;
    input.items(header.charcnt, 1)?;
    input.items(header.leapcnt, time_size + 4)?;
    input.items(header.isstdcnt, 1)?;
    input.items(header.isutcnt, 1)?;
    Ok(())
}

fn read_block(input: &mut Octets, header: &Header, time_size: usize) -> Result<Block, String> {
    if header.typecnt == 0 || header.charcnt == 0 {
        return Err("typecnt and charcnt must not be zero".into());
    }
    for count in [header.isutcnt, header.isstdcnt] {
        if count != 0 && count != header.typecnt {
            return Err("isutcnt and isstdcnt must be zero or typecnt".into());
        }
    }
    let times = input.items(header.timecnt, time_size)?;
    let types = input.octets(header.timecnt)?;
    let records = input.items(header.typecnt, 6)?;
    let designations = input.octets(header.charcnt)?;
    let leaps = input.items(header.leapcnt, time_size + 4)?;
    let isstd = input.octets(header.isstdcnt)?;
    let isut = input.octets(header.isutcnt)?;

    // Every type is checked, also one that no transition uses.
    let kinds = records
        .into_iter()
        .map(|record| read_kind(record, &designations))
        .collect::<Result<Vec<Kind>, String>>()?;

    let mut changes: Vec<Change> = Vec::new();
    for (time, index) in times.into_iter().zip(types) {
        let at = signed(time);
        if changes.last().is_some_and(|earlier| earlier.at >= at) {
            return Err("transition times are not strictly ascending".into());
        }
        let kind = kinds.get(usize::from(index));
        let kind = kind.ok_or("transition type out of range")?.clone();
        changes.push(Change { at, kind });
    }

    if isstd.iter().chain(&isut).any(|value| *value > 1) {
        return Err("a standard/wall or UT/local indicator is not 0 or 1".into());
    }
    // Without standard/wall indicators every type counts as wall time.
    let wall = |index: usize| isstd.get(index).is_none_or(|value| *value == 0);
    if (0..isut.len()).any(|index| isut[index] == 1 && wall(index)) {
        return Err("a UT indicator without its standard indicator".into());
    }

    let leaps = leaps
        .into_iter()
        .map(|record| (signed(&record[..time_size]), signed(&record[time_size..])))
        .collect::<Vec<_>>();
    check_leaps(&leaps, header.version)?;

    Ok(Block {
        initial: kinds[0].clone(),
        changes,
        leaps,
    })
}

fn read_kind(record: &[u8], designations: &[u8]) -> Result<Kind, String> {
    let offset = signed(&record[..4]) as i32;
    if offset == i32::MIN {
        return Err("utoff must not be -2^31".into());
    }
    let dst = match record[4] {
        0 => false,
        1 => true,
        other => return Err(format!("isdst is {other}")),
    };
    let tail = designations.get(usize::from(record[5])..);
    let tail = tail
        .filter(|tail| !tail.is_empty())
        .ok_or("designation index out of range")?;
    let end = tail.iter().position(|octet| *octet == 0);
    let octets = &tail[..end.ok_or("designation without a NUL")?];
    let name = if octets.iter().all(|o| designation_octet(u32::from(*o))) {
        octets.iter().map(|o| char::from(*o)).collect()
    } else {
        numeric_designation(offset)
    };
    Ok(Kind { offset, dst, name })
}

/// "-10" or "+0530" (section 4). Zero is "+00", since "-00" means something
/// else.
fn numeric_designation(offset: i32) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let seconds = offset.unsigned_abs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if seconds != 0 {
        format!("{sign}{hours:02}{minutes:02}{seconds:02}")
    } else if minutes != 0 {
        format!("{sign}{hours:02}{minutes:02}")
    } else {
        format!("{sign}{hours:02}")
    }
}

/// The leap-second rules of section 3.2.
fn check_leaps(leaps: &[(i64, i64)], version: u8) -> Result<(), String> {
    for (index, &(at, correction)) in leaps.iter().enumerate() {
        let previous = if index == 0 {
            if at < 0 {
                return Err("the first leap second is before 1970".into());
            }
            if version < 4 && correction.abs() != 1 {
                return Err("leap-second table truncated at the start".into());
            }
            // The first leap second is positive if and only if its correction
            // is. This gives the correction before it, also in a truncated table.
            if correction > 0 {
                correction - 1
            } else {
                correction + 1
            }
        } else {
            let (earlier, previous) = leaps[index - 1];
            if earlier >= at {
                return Err("leap seconds are not strictly ascending".into());
            }
            previous
        };
        if correction == previous && version >= 4 && index + 1 == leaps.len() {
            // This is the expiration time, which can be any second.
            continue;
        }
        if (correction - previous).abs() != 1 {
            return Err("a leap-second correction does not differ by one".into());
        }
        // The correction changes at the inserted 23:59:60, or at the 00:00:00
        // that follows a deleted 23:59:59. Less the smaller of the two
        // corrections, either one is the Unix time of the start of a month.
        let unix = i128::from(at) - i128::from(correction.min(previous));
        let day = unix.div_euclid(DAY);
        let starts_month = (1..=12).any(|month| month_start(year_of(day), month) == day);
        if unix.rem_euclid(DAY) != 0 || !starts_month {
            return Err("a leap second is not at the end of a UTC month".into());
        }
    }
    Ok(())
}

/// The structure of a whole file, before leap seconds are refused and the
/// footer is compared with the data.
fn read_file(bytes: &[u8]) -> Result<(u8, Block, Option<Footer>), String> {
    let mut input = Octets { rest: bytes };
    let header = read_header(&mut input)?;
    if header.version == 1 {
        let block = read_block(&mut input, &header, 4)?;
        if !input.rest.is_empty() {
            return Err("octets after a version 1 data block".into());
        }
        return Ok((1, block, None));
    }
    skip_block(&mut input, &header, 4)?;
    let second = read_header(&mut input)?;
    if second.version != header.version {
        return Err("the two headers differ in version".into());
    }
    let block = read_block(&mut input, &second, 8)?;

    // Section 3.3: NL, TZ string, NL.
    let rest = input.rest.strip_prefix(b"\n");
    let rest = rest.ok_or("no newline before the TZ string")?;
    let end = rest.iter().position(|octet| *octet == b'\n');
    let end = end.ok_or("no newline after the TZ string")?;
    if end + 1 != rest.len() {
        return Err("octets after the footer".into());
    }
    let text = std::str::from_utf8(&rest[..end]).map_err(|error| error.to_string())?;
    let footer = if text.is_empty() {
        None
    } else {
        Some(parse_tz(text, header.version >= 3)?)
    };
    Ok((header.version, block, footer))
}

/// Decodes a whole TZif file, version 1 to 4.
pub fn decode(bytes: &[u8]) -> Result<Zone, String> {
    let (version, block, footer) = read_file(bytes)?;
    if !block.leaps.is_empty() {
        return Err("leap-second records need a leap-aware clock".into());
    }
    // Section 3.3: the TZ string, evaluated at the last transition, must give
    // the type of that transition.
    if let (Some(last), Some(footer)) = (block.changes.last(), &footer) {
        let kind = footer.kind(last.at);
        if kind != last.kind {
            return Err(format!(
                "the footer gives {kind:?} at the last transition, not {:?}",
                last.kind
            ));
        }
    }
    Ok(Zone {
        version,
        initial: block.initial,
        explicit: block.changes,
        footer,
    })
}

impl Zone {
    /// The kind in force at any instant. Section 3.2 gives instants on or after
    /// the last transition to the TZ string, and all of them if there are no
    /// transitions.
    pub fn kind(&self, unix: i64) -> Kind {
        let after_data = self.explicit.last().is_none_or(|last| unix >= last.at);
        if let (true, Some(footer)) = (after_data, &self.footer) {
            return footer.kind(unix);
        }
        let current = self.explicit.iter().rev().find(|c| c.at <= unix);
        current.map_or(&self.initial, |c| &c.kind).clone()
    }

    /// Every change with `from <= at < to`, strictly increasing: the explicit
    /// ones, then those of the footer strictly after the last explicit one. An
    /// explicit change is kept even if it alters nothing. A footer change is
    /// listed only if it takes effect, so DST all year has none. The work grows
    /// with the number of years asked for.
    pub fn changes(&self, from: i64, to: i64) -> Vec<Change> {
        let inside = |change: &&Change| from <= change.at && change.at < to;
        let mut changes: Vec<Change> = self.explicit.iter().filter(inside).cloned().collect();
        let start = match self.explicit.last() {
            // Nothing can follow the last i64.
            Some(last) => last.at.checked_add(1).map(|next| from.max(next)),
            None => Some(from),
        };
        if let (Some(start), Some(footer)) = (start, &self.footer) {
            changes.extend(footer.changes(start, to));
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Appendix B, octet for octet.

    /// B.1: UTC with leap seconds, version 1.
    const UTC: &str = "
        545a69660000000000000000000000000000000000000001000000010000001b
        0000000000000001000000040000000000005554430004b258000000000105a4
        ec010000000207861f820000000309675303000000040b488684000000050d2b
        0b85000000060f0c3f060000000710ed72870000000812cea60800000009159f
        ca890000000a1780fe0a0000000b1962318b0000000c1d25ea0c0000000d21da
        e50d0000000e259e9d8e0000000f277fd10f000000102a50f590000000112c32
        2911000000122e135c920000001330e724130000001433b8489400000015368c
        10150000001643b71b9600000017495c0797000000184fef9318000000195593
        2d990000001a5868469a0000001b0000";

    /// B.2: Pacific/Honolulu, version 2.
    const HONOLULU: &str = "
        545a696632000000000000000000000000000000000000060000000600000000
        00000007000000060000001480000000bb054348bb217158cb893dc8d223f470
        d2614938d58d734801020103040105ffff6c020000ffff6c580004ffff7a6801
        08ffff7a68010cffff7a680110ffff736000044c4d5400485354004844540048
        57540048505400000000000100000000000100545a6966320000000000000000
        00000000000000000000060000000600000000000000070000000600000014ff
        ffffff74e070beffffffffbb054348ffffffffbb217158ffffffffcb893dc8ff
        ffffffd223f470ffffffffd2614938ffffffffd58d734801020103040105ffff
        6c020000ffff6c580004ffff7a680108ffff7a68010cffff7a680110ffff7360
        00044c4d54004853540048445400485754004850540000000000010000000000
        01000a48535431300a";

    /// B.3: Pacific/Johnston, version 2, truncated at the end.
    const JOHNSTON: &str = "
        545a696632000000000000000000000000000000000000000000000000000000
        00000000000000010000000100000000000000545a6966320000000000000000
        00000000000000000000000000000000000000000000080000000700000018ff
        ffffff74e070beffffffffbb054348ffffffffbb217158ffffffffcb893dc8ff
        ffffffd223f470ffffffffd2614938ffffffffd58d73480000000040cf8d8002
        03020405020601ffff6c020004000000000000ffff6c580008ffff7a68010cff
        ff7a680110ffff7a680114ffff736000082d3030004c4d540048535400484454
        0048575400485054000a0a";

    /// B.4: Asia/Jerusalem, version 3, truncated at the start.
    const JERUSALEM: &str = "
        545a696633000000000000000000000000000000000000000000000000000000
        00000000000000010000000100000000000000545a6966330000000000000000
        0000000000000000000000000000000000000000000001000000020000000800
        0000007fe817800100000000000000001c2000042d303000495354000a495354
        2d324944542c4d332e342e342f32362c4d31302e352e300a";

    /// B.5: Europe/London, version 4, with a truncated leap-second table that
    /// expires.
    const LONDON: &str = "
        545a696634000000000000000000000000000000000000000000000000000000
        00000000000000010000000100000000000000545a6966340000000000000000
        0000000000000000000000000000000000000200000001000000020000000800
        00000061cf999b010000000000000000000000042d303000474d540000000000
        5868469a0000001b00000000667dfd1b0000001b0a474d54304253542c4d332e
        352e302f312c4d31302e352e300a";

    fn octets(hex: &str) -> Vec<u8> {
        let digits: Vec<u32> = hex.chars().filter_map(|c| c.to_digit(16)).collect();
        digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[high, low]| (high * 16 + low) as u8)
            .collect()
    }

    fn kind(offset: i32, dst: bool, name: &str) -> Kind {
        let name = name.to_string();
        Kind { offset, dst, name }
    }

    fn change(at: i64, kind: &Kind) -> Change {
        let kind = kind.clone();
        Change { at, kind }
    }

    /// A data block to be written out, by default the smallest valid one.
    #[derive(Clone)]
    struct Raw {
        times: Vec<i64>,
        types: Vec<u8>,
        kinds: Vec<(i32, u8, u8)>,
        names: Vec<u8>,
        leaps: Vec<(i64, i32)>,
        isstd: Vec<u8>,
        isut: Vec<u8>,
    }

    fn raw() -> Raw {
        Raw {
            times: vec![],
            types: vec![],
            kinds: vec![(0, 0, 0)],
            names: b"UTC\0".to_vec(),
            leaps: vec![],
            isstd: vec![],
            isut: vec![],
        }
    }

    impl Raw {
        fn write(&self, version: u8, wide: bool) -> Vec<u8> {
            let time = |t: i64| t.to_be_bytes()[if wide { 0 } else { 4 }..].to_vec();
            let mut out = b"TZif".to_vec();
            out.push(version);
            out.extend([0; 15]);
            for count in [
                self.isut.len(),
                self.isstd.len(),
                self.leaps.len(),
                self.times.len(),
                self.kinds.len(),
                self.names.len(),
            ] {
                out.extend((count as u32).to_be_bytes());
            }
            out.extend(self.times.iter().flat_map(|t| time(*t)));
            out.extend(&self.types);
            for (offset, dst, name) in &self.kinds {
                out.extend(offset.to_be_bytes());
                out.extend([*dst, *name]);
            }
            out.extend(&self.names);
            for (at, correction) in &self.leaps {
                out.extend(time(*at));
                out.extend(correction.to_be_bytes());
            }
            out.extend(&self.isstd);
            out.extend(&self.isut);
            out
        }

        /// A whole file, with a placeholder version 1 block from version 2 on.
        fn file(&self, version: u8, footer: &str) -> Vec<u8> {
            if version == 0 {
                return self.write(0, false);
            }
            let mut out = raw().write(version, false);
            out.extend(self.write(version, true));
            out.extend(format!("\n{footer}\n").bytes());
            out
        }

        fn error(&self) -> String {
            let narrow = decode(&self.file(0, "")).unwrap_err();
            assert_eq!(decode(&self.file(b'4', "")).unwrap_err(), narrow);
            narrow
        }
    }

    // 2024-01-01T00:00:00Z, a leap year that starts on a Monday.
    const Y2024: i64 = 1_704_067_200;
    // 2023-01-01T00:00:00Z.
    const Y2023: i64 = Y2024 - 365 * 86_400;
    const HOUR: i64 = 3600;
    const DAYS: i64 = 86_400;

    fn footer_zone(text: &str) -> Zone {
        Zone {
            version: 3,
            initial: kind(1, false, "unused"),
            explicit: vec![],
            footer: Some(parse_footer(text).unwrap()),
        }
    }

    // --------------------------------------------------------- calendar

    #[test]
    fn calendar_walk() {
        // From 1970-01-01, a Thursday, forwards and backwards day by day.
        let (mut year, mut month, mut date, mut week) = (1970, 1, 1, 4);
        for day in 0..450 * 366 {
            assert_eq!(year_of(day), year);
            assert_eq!(month_start(year, month) + date - 1, day);
            assert_eq!(weekday(day), week);
            week = (week + 1) % 7;
            date += 1;
            if date > month_length(year, month) {
                (month, date) = (month + 1, 1);
            }
            if month > 12 {
                (year, month) = (year + 1, 1);
            }
        }
        assert!(year > 2400);
        let (mut year, mut month, mut date, mut week) = (1970, 1, 1, 4);
        for day in 0..2500 * 366 {
            assert_eq!(year_of(-day), year);
            assert_eq!(month_start(year, month) + date - 1, -day);
            assert_eq!(weekday(-day), week);
            week = (week + 6) % 7;
            date -= 1;
            if date == 0 {
                month -= 1;
                if month == 0 {
                    (year, month) = (year - 1, 12);
                }
                date = month_length(year, month);
            }
        }
        assert!(year < -400);
    }

    #[test]
    fn calendar_known_days() {
        let leap = [2024, 2000, 1600, 0, -4, -400];
        let common = [2023, 1900, 2100, -1, -100];
        assert!(leap.into_iter().all(is_leap));
        assert!(!common.into_iter().any(is_leap));
        assert_eq!(year_start(1970), 0);
        assert_eq!(year_start(1971), 365);
        assert_eq!(year_start(1969), -365);
        assert_eq!(year_start(2024) * DAY, i128::from(Y2024));
        // The dates that Appendix B prints beside its transition times.
        assert_eq!(
            month_start(1947, 6) + 7,
            (-712_150_200_i128).div_euclid(DAY)
        );
        assert_eq!(month_start(2004, 6) + 15, 1_087_344_000 / DAY);
    }

    // ------------------------------------------------------- Appendix B

    #[test]
    fn appendix_b1_utc_with_leap_seconds() {
        let bytes = octets(UTC);
        assert_eq!(bytes.len(), 272);
        let (version, block, footer) = read_file(&bytes).unwrap();
        assert_eq!((version, footer), (1, None));
        assert_eq!(block.initial, kind(0, false, "UTC"));
        assert_eq!(block.changes, []);
        assert_eq!(block.leaps.len(), 27);
        assert_eq!(block.leaps[0], (78_796_800, 1));
        assert_eq!(block.leaps[1], (94_694_401, 2));
        assert_eq!(block.leaps[21], (915_148_821, 22));
        assert_eq!(block.leaps[26], (1_483_228_826, 27));
        assert!(decode(&bytes).unwrap_err().contains("leap-aware"));
    }

    fn hawaii() -> [Kind; 6] {
        [
            kind(-37_886, false, "LMT"),
            kind(-37_800, false, "HST"),
            kind(-34_200, true, "HDT"),
            kind(-34_200, true, "HWT"),
            kind(-34_200, true, "HPT"),
            kind(-36_000, false, "HST"),
        ]
    }

    fn hawaii_changes() -> Vec<Change> {
        let [_, old, summer, war, peace, new] = &hawaii();
        vec![
            change(-2_334_101_314, old),
            change(-1_157_283_000, summer),
            change(-1_155_436_200, old),
            change(-880_198_200, war),
            change(-769_395_600, peace),
            change(-765_376_200, old),
            change(-712_150_200, new),
        ]
    }

    #[test]
    fn appendix_b2_honolulu() {
        let bytes = octets(HONOLULU);
        assert_eq!(bytes.len(), 329);
        let zone = decode(&bytes).unwrap();
        let [lmt, old, summer, _, _, new] = hawaii();
        assert_eq!(zone.version, 2);
        assert_eq!(zone.initial, lmt);
        assert_eq!(zone.explicit, hawaii_changes());
        let footer = Footer {
            std: new.clone(),
            dst: None,
        };
        assert_eq!(zone.footer, Some(footer));
        // The two lookups that the RFC works through.
        assert_eq!(zone.kind(-1_156_939_200), summer);
        assert_eq!(zone.kind(1_546_300_800), new);
        // Either side of a transition.
        assert_eq!(zone.kind(-2_334_101_315), lmt);
        assert_eq!(zone.kind(-2_334_101_314), old);
        assert_eq!(zone.kind(i64::MIN), lmt);
        assert_eq!(zone.kind(i64::MAX), new);
        let half_open = zone.changes(-1_157_283_000, -880_198_200);
        assert_eq!(half_open, hawaii_changes()[1..3]);
        assert_eq!(zone.changes(-712_150_199, 1 << 40), []);
    }

    #[test]
    fn appendix_b2_version_1_block() {
        // The version 1 half is a valid version 1 file on its own.
        let mut bytes = octets(HONOLULU);
        bytes.truncate(147);
        bytes[4] = 0;
        let zone = decode(&bytes).unwrap();
        let mut expected = hawaii_changes();
        expected[0].at = -2_147_483_648;
        assert_eq!((zone.version, zone.footer), (1, None));
        assert_eq!(zone.explicit, expected);
    }

    #[test]
    fn appendix_b3_johnston() {
        let bytes = octets(JOHNSTON);
        assert_eq!(bytes.len(), 235);
        let zone = decode(&bytes).unwrap();
        let unspecified = kind(0, false, "-00");
        let mut expected = hawaii_changes();
        expected.push(change(1_087_344_000, &unspecified));
        assert_eq!(zone.version, 2);
        assert_eq!(zone.initial, hawaii()[0]);
        assert_eq!(zone.explicit, expected);
        assert_eq!(zone.footer, None);
        assert_eq!(zone.kind(1_087_343_999), hawaii()[5]);
        assert_eq!(zone.kind(4_000_000_000), unspecified);
        assert_eq!(zone.changes(i64::MIN, i64::MAX), expected);
    }

    #[test]
    fn appendix_b4_jerusalem() {
        let bytes = octets(JERUSALEM);
        assert_eq!(bytes.len(), 152);
        let zone = decode(&bytes).unwrap();
        let (ist, idt) = (kind(7200, false, "IST"), kind(10_800, true, "IDT"));
        assert_eq!(zone.version, 3);
        assert_eq!(zone.initial, kind(0, false, "-00"));
        assert_eq!(zone.explicit, [change(2_145_916_800, &ist)]);
        // 2038 starts on a Friday, so 1 March is a Monday and the fourth
        // Thursday is 25 March. 26 hours on is 02:00 on the 26th, 00:00Z. The
        // last Sunday of October is the 31st, and 02:00 IDT is 23:00Z before.
        let start = 2_145_916_800 + 84 * DAYS;
        let end = 2_145_916_800 + 303 * DAYS - HOUR;
        let both = vec![change(start, &idt), change(end, &ist)];
        assert_eq!(zone.footer.as_ref().unwrap().year(2038), both);
        assert_eq!(zone.kind(start - 1), ist);
        assert_eq!(zone.kind(start), idt);
        assert_eq!(zone.kind(end), ist);
        let all = [zone.explicit.clone(), both].concat();
        assert_eq!(zone.changes(0, 2_145_916_800 + 365 * DAYS), all);
        // The rules of earlier years are not used.
        assert_eq!(zone.changes(0, 2_145_916_800), []);
        assert_eq!(zone.kind(Y2024 + 180 * DAYS), zone.initial);
    }

    #[test]
    fn appendix_b5_london_with_leap_seconds() {
        let bytes = octets(LONDON);
        assert_eq!(bytes.len(), 174);
        let (version, block, footer) = read_file(&bytes).unwrap();
        assert_eq!(version, 4);
        assert_eq!(block.initial, kind(0, false, "-00"));
        let gmt = kind(0, false, "GMT");
        // 2022-01-01T00:00:00Z plus 27 leap seconds.
        assert_eq!(block.changes, [change(1_640_995_227, &gmt)]);
        assert_eq!(block.leaps, [(1_483_228_826, 27), (1_719_532_827, 27)]);
        let sunday = |month, time| Rule {
            day: Day::Weekday {
                month,
                week: 5,
                day: 0,
            },
            time,
        };
        let bst = kind(3600, true, "BST");
        let dst = Some((bst, sunday(3, HOUR), sunday(10, 2 * HOUR)));
        assert_eq!(footer, Some(Footer { std: gmt, dst }));
        assert!(decode(&bytes).unwrap_err().contains("leap-aware"));
    }

    // ------------------------------------------------------- TZ strings

    #[test]
    fn footer_new_york() {
        let footer = parse_footer("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let (est, edt) = (kind(-18_000, false, "EST"), kind(-14_400, true, "EDT"));
        let sunday = |month, week| Rule {
            day: Day::Weekday {
                month,
                week,
                day: 0,
            },
            time: 7200,
        };
        assert_eq!(footer.std, est);
        let dst = Some((edt.clone(), sunday(3, 2), sunday(11, 1)));
        assert_eq!(footer.dst, dst);
        // 10 March 2024 02:00 EST is 07:00Z, 3 November 02:00 EDT is 06:00Z.
        let start = Y2024 + 69 * DAYS + 7 * HOUR;
        let end = Y2024 + 307 * DAYS + 6 * HOUR;
        assert_eq!(footer.year(2024), [change(start, &edt), change(end, &est)]);
        assert_eq!(footer.kind(start - 1), est);
        assert_eq!(footer.kind(start), edt);
        assert_eq!(footer.kind(end - 1), edt);
        assert_eq!(footer.kind(end), est);
    }

    #[test]
    fn footer_negative_times() {
        // Nuuk. The last Sundays of 2024 are 31 March and 27 October. Both
        // changes are at 01:00Z: 30 March 23:00 at -02, 27 October 00:00 at -01.
        let spring = Y2024 + 90 * DAYS + HOUR;
        let autumn = Y2024 + 300 * DAYS + HOUR;
        let footer = parse_footer("<-02>2<-01>,M3.5.0/-1,M10.5.0/0").unwrap();
        let (std, dst) = (kind(-7200, false, "-02"), kind(-3600, true, "-01"));
        let expected = [change(spring, &dst), change(autumn, &std)];
        assert_eq!(footer.year(2024), expected);
        // The example of section 3.3.2 has the same instants, an hour west.
        let footer = parse_footer("<-03>3<-02>,M3.5.0/-2,M10.5.0/-1").unwrap();
        let (std, dst) = (kind(-10_800, false, "-03"), kind(-7200, true, "-02"));
        let expected = [change(spring, &dst), change(autumn, &std)];
        assert_eq!(footer.year(2024), expected);
    }

    #[test]
    fn footer_dublin_negative_dst() {
        // DST is winter time: it ends in March and starts in October.
        let footer = parse_footer("IST-1GMT0,M10.5.0,M3.5.0/1").unwrap();
        let (ist, gmt) = (kind(3600, false, "IST"), kind(0, true, "GMT"));
        let spring = Y2024 + 90 * DAYS + HOUR;
        let autumn = Y2024 + 300 * DAYS + HOUR;
        let expected = [change(spring, &ist), change(autumn, &gmt)];
        assert_eq!(footer.year(2024), expected);
        assert_eq!(footer.kind(Y2024), gmt);
        assert_eq!(footer.kind(spring), ist);
        assert_eq!(footer.kind(autumn), gmt);
        assert_eq!(footer.kind(Y2024 + 366 * DAYS), gmt);
    }

    #[test]
    fn footer_southern() {
        // 7 April 2024 03:00 at +11 is 16:00Z on the 6th, and 6 October 02:00
        // at +10 is 16:00Z on the 5th.
        let zone = footer_zone("AEST-10AEDT,M10.1.0,M4.1.0/3");
        let (std, dst) = (kind(36_000, false, "AEST"), kind(39_600, true, "AEDT"));
        let end = Y2024 + 96 * DAYS + 16 * HOUR;
        let start = Y2024 + 278 * DAYS + 16 * HOUR;
        let both = [change(end, &std), change(start, &dst)];
        assert_eq!(zone.changes(Y2024, Y2024 + 366 * DAYS), both);
        assert_eq!(zone.kind(Y2024), dst);
        assert_eq!(zone.kind(end), std);
        assert_eq!(zone.kind(start), dst);
    }

    #[test]
    fn footer_all_year_dst() {
        // Section 3.3.1, then POSIX and Appendix A: both permanent -04 by the name EDT.
        for (text, first) in [
            ("XXX3EDT4,0/0,J365/23", 3 * HOUR),
            ("EST5EDT,0/0,J365/25", 5 * HOUR),
        ] {
            let zone = footer_zone(text);
            let edt = kind(-14_400, true, "EDT");
            let footer = zone.footer.as_ref().unwrap();
            let std = footer.std.clone();
            // As written, DST ends when the next year starts it.
            let next = Y2024 + 366 * DAYS + first;
            let both = [change(Y2024 + first, &edt), change(next, &std)];
            assert_eq!(footer.year(2024), both);
            assert_eq!(footer.year(2025)[0], change(next, &edt));
            for at in [next - 1, next, next + 1, 0, i64::MIN, i64::MAX] {
                assert_eq!(zone.kind(at), edt);
            }
            assert_eq!(zone.changes(-(1 << 38), 1 << 38), []);
        }
        // A file that ends in DST for good agrees with such a footer.
        let mut data = raw();
        data.names = b"EST\0EDT\0".to_vec();
        data.kinds = vec![(-18_000, 0, 0), (-14_400, 1, 4)];
        (data.times, data.types) = (vec![Y2024 + 5 * HOUR], vec![1]);
        let bytes = data.file(b'2', "XXX3EDT4,0/0,J365/23");
        let zone = decode(&bytes).unwrap();
        assert_eq!(zone.changes(i64::MIN, 1 << 38), zone.explicit);
    }

    #[test]
    fn footer_rules_that_meet_or_overlap() {
        let never = |text: &str, expected: Kind| {
            let zone = footer_zone(text);
            assert_eq!(zone.changes(Y2023, Y2024 + 900 * DAYS), [], "{text}");
            for hour in 0..24 * 400 {
                assert_eq!(zone.kind(Y2023 + hour * HOUR), expected, "{text}");
            }
        };
        // The end comes an hour after the next start.
        never("EST5EDT,0/0,J365/26", kind(-14_400, true, "EDT"));
        // The start comes a week into the next year, after its end.
        never("AAA0BBB,J365/167,0/0", kind(0, false, "AAA"));
        // Start and end are one instant, so there is no DST.
        never("AAA0BBB,J1/0,J1/1", kind(0, false, "AAA"));
        // An hour of standard time is left.
        let zone = footer_zone("EST5EDT,0/0,J365/24");
        let changes = zone.changes(Y2024, Y2024 + 366 * DAYS);
        let (est, edt) = (kind(-18_000, false, "EST"), kind(-14_400, true, "EDT"));
        let expected = [
            change(Y2024 + 4 * HOUR, &est),
            change(Y2024 + 5 * HOUR, &edt),
        ];
        assert_eq!(changes, expected);
    }

    #[test]
    fn footer_julian_days() {
        let footer = parse_footer("AAA0BBB,J59/0,J60/0").unwrap();
        let days = |year: i64, start: i64| -> Vec<i64> {
            let changes = footer.year(year);
            changes.iter().map(|c| (c.at - start) / HOUR).collect()
        };
        // 28 February, then 1 March, whatever is between them. The end is in
        // DST, one hour east.
        assert_eq!(days(2023, Y2023), [58 * 24, 59 * 24 - 1]);
        assert_eq!(days(2024, Y2024), [58 * 24, 60 * 24 - 1]);
        let footer = parse_footer("AAA0BBB,J1/0,J365/0").unwrap();
        assert_eq!(footer.year(2024)[1].at, Y2024 + 365 * DAYS - HOUR);
        assert_eq!(footer.year(2023)[1].at, Y2023 + 364 * DAYS - HOUR);
    }

    #[test]
    fn footer_zero_based_days() {
        // Day 59 is 29 February or 1 March.
        let footer = parse_footer("AAA0BBB,0/0,59/1").unwrap();
        assert_eq!(footer.year(2024)[0].at, Y2024);
        assert_eq!(footer.year(2024)[1].at, Y2024 + 59 * DAYS);
        assert_eq!(footer.year(2023)[1].at, Y2023 + 59 * DAYS);
        // Day 365 is 31 December, or 1 January after a common year.
        let footer = parse_footer("AAA0BBB,100/0,365/1").unwrap();
        assert_eq!(footer.year(2024)[1].at, Y2024 + 365 * DAYS);
        assert_eq!(footer.year(2023)[1].at, Y2024);
    }

    #[test]
    fn footer_weeks() {
        let at = |month: i64, week, day| {
            let day = Day::Weekday { month, week, day };
            let first = month_start(2024, month);
            Rule { day, time: 0 }.local(2024) / DAY - first + 1
        };
        // February 2024 starts on a Thursday and has five of them.
        assert_eq!(at(2, 1, 4), 1);
        assert_eq!(at(2, 1, 3), 7);
        assert_eq!(at(2, 5, 4), 29);
        // Its fourth Friday is also its last.
        assert_eq!(at(2, 4, 5), 23);
        assert_eq!(at(2, 5, 5), 23);
        assert_eq!(at(12, 5, 0), 29);
        assert_eq!(at(12, 5, 2), 31);
    }

    #[test]
    fn footer_offsets_and_names() {
        let std = |text: &str| parse_footer(text).unwrap().std;
        assert_eq!(std("<+03>-3"), kind(10_800, false, "+03"));
        assert_eq!(std("<+0330>-3:30"), kind(12_600, false, "+0330"));
        assert_eq!(std("LMT+0:00:01"), kind(-1, false, "LMT"));
        assert_eq!(std("LMT-0:30:15"), kind(1815, false, "LMT"));
        assert_eq!(std("AAA24:59:59"), kind(-89_999, false, "AAA"));
        assert_eq!(std("AAA05"), kind(-18_000, false, "AAA"));
        assert_eq!(std("ABCDEF-14"), kind(50_400, false, "ABCDEF"));
        let footer = parse_footer("AAA-24:59:59<B-1>,1/+167:59:59,2/-167:0:1").unwrap();
        let (dst, start, end) = footer.dst.unwrap();
        assert_eq!(dst, kind(93_599, true, "B-1"));
        assert_eq!((start.day, start.time), (Day::Zero(1), 604_799));
        assert_eq!((end.day, end.time), (Day::Zero(2), -601_201));
    }

    #[test]
    fn footer_malformed() {
        for text in [
            "",
            "EST",
            "5",
            "ES5",
            "ABCDEFG5",
            "E1T5",
            "<+03-3",
            "<+3>-3",
            "<+0 3>-3",
            "<>3",
            "<<+03>>-3",
            ":EST5",
            "America/New_York",
            "EST5 ",
            "EST25",
            "EST--5",
            "EST5:60",
            "EST5:00:60",
            "EST5:",
            "EST5:00:",
            "EST5:00:00:00",
            "EST99999999999999999999",
            "EST5EDT",
            "EST5EDT4",
            "EST5EDT,",
            "EST5,M3.2.0,M11.1.0",
            "EST5EDT,M3.2.0",
            "EST5EDT,M3.2.0,",
            "EST5EDT,M3.2.0,M11.1.0,",
            "EST5EDT,M3.2.0,M11.1.0 ",
            "EST5EDT,M3.2.0,M11.1.0/",
            "EST5EDT,M3.2.0/168,M11.1.0",
            "EST5EDT,M3.2.0/-168,M11.1.0",
            "EST5EDT,M3.2.0/2:60,M11.1.0",
            "EST5EDT,M0.2.0,M11.1.0",
            "EST5EDT,M13.2.0,M11.1.0",
            "EST5EDT,M3.0.0,M11.1.0",
            "EST5EDT,M3.6.0,M11.1.0",
            "EST5EDT,M3.2.7,M11.1.0",
            "EST5EDT,M3.2,M11.1.0",
            "EST5EDT,M3.-2.0,M11.1.0",
            "EST5EDT,J0,J365",
            "EST5EDT,J1,J366",
            "EST5EDT,0,366",
            "EST5EDT,-1,365",
            "EST5EDT,j1,J365",
            "EST5\u{c9}DT,0,1",
        ] {
            assert!(parse_footer(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn footer_across_years() {
        // Rules whose instants fall in another UTC or local year, or on both
        // sides of a year boundary, and ordinary ones.
        for text in [
            "<+14>-14<+15>,J1/0,J180/0",
            "<-12>12<-11>,J180/0,J365/24",
            "AAA0BBB,J1/-167,J365/167",
            "AAA0BBB,J200,J1/-167",
            "AAA0BBB,J365/167,J30/0",
            "AAA-24AAB-23,365/167,100/-167",
            "AAA0BBB,365/0,M1.2.0",
            "EST5EDT,M3.2.0,M11.1.0",
            "IST-1GMT0,M10.5.0,M3.5.0/1",
        ] {
            let zone = footer_zone(text);
            let footer = zone.footer.as_ref().unwrap();
            let mut all = Vec::new();
            for year in -3..=10_003 {
                all.extend(footer.year(year));
            }
            let mut sorted = all.clone();
            sorted.sort_by_key(|c| c.at);
            if text == "AAA0BBB,J1/-167,J365/167" {
                // Each end comes after the next start: DST all year.
                let dst = footer.dst.as_ref().unwrap().0.clone();
                assert_ne!(all, sorted);
                assert!(sorted.iter().all(|c| zone.kind(c.at) == dst));
                continue;
            }
            assert_eq!(all, sorted, "{text}");
            for pair in sorted.windows(2) {
                assert_ne!(pair[0].kind, pair[1].kind, "{text}");
                assert_eq!(zone.kind(pair[0].at), pair[0].kind, "{text}");
                assert_eq!(zone.kind(pair[1].at - 1), pair[0].kind, "{text}");
                let found = zone.changes(pair[0].at, pair[1].at);
                assert_eq!(found, pair[..1], "{text}");
            }
            let end = sorted.last().unwrap().at;
            let start = sorted[0].at;
            let found = zone.changes(start, end);
            assert_eq!(found, sorted[..sorted.len() - 1], "{text}");
        }
        // 1 January 2024 00:00 at +14 is 10:00Z on 31 December 2023.
        let footer = parse_footer("<+14>-14<+15>,J1/0,J180/0").unwrap();
        assert_eq!(footer.year(2024)[0].at, Y2024 - 14 * HOUR);
        assert!(!footer.kind(Y2024 - 14 * HOUR - 1).dst);
        assert!(footer.kind(Y2024 - 14 * HOUR).dst);
    }

    #[test]
    fn extreme_instants() {
        let zone = footer_zone("EST5EDT,M3.2.0,M11.1.0");
        for at in [i64::MIN, i64::MAX] {
            zone.kind(at);
            assert!(zone.footer.as_ref().unwrap().year(at).is_empty());
        }
        let year = 366 * DAYS;
        assert!(!zone.changes(i64::MIN, i64::MIN + year).is_empty());
        assert!(!zone.changes(i64::MAX - year, i64::MAX).is_empty());
        assert_eq!(zone.changes(5, 5), []);
        assert_eq!(zone.changes(i64::MAX, i64::MIN), []);
    }

    // ------------------------------------------------------------ files

    #[test]
    fn no_transitions() {
        // Section 3.2: the TZ string if there is one, otherwise time type 0.
        let zone = decode(&raw().file(b'2', "EST5")).unwrap();
        assert_eq!(zone.initial, kind(0, false, "UTC"));
        assert_eq!(zone.kind(0), kind(-18_000, false, "EST"));
        let zone = decode(&raw().file(b'2', "")).unwrap();
        assert_eq!(zone.kind(0), kind(0, false, "UTC"));
        let zone = decode(&raw().file(0, "")).unwrap();
        assert_eq!((zone.version, zone.kind(0)), (1, zone.initial));
    }

    #[test]
    fn explicit_changes_are_kept() {
        // A no-op, then a new name, then only a new flag.
        let mut data = raw();
        data.names = b"UTC\0ZZZ\0".to_vec();
        data.kinds = vec![(0, 0, 0), (0, 0, 4), (0, 1, 5)];
        (data.times, data.types) = (vec![-1, 0, 7], vec![0, 1, 2]);
        let zone = decode(&data.file(b'2', "")).unwrap();
        let expected = [
            change(-1, &kind(0, false, "UTC")),
            change(0, &kind(0, false, "ZZZ")),
            // A designation may be the tail of another.
            change(7, &kind(0, true, "ZZ")),
        ];
        assert_eq!(zone.explicit, expected);
        assert_eq!(zone.changes(-1, 8), expected);
        assert_eq!(zone.changes(0, 7), expected[1..2]);
    }

    #[test]
    fn footer_must_agree_with_last_transition() {
        let mut data = raw();
        data.names = b"EST\0EDT\0".to_vec();
        data.kinds = vec![(-18_000, 0, 0), (-14_400, 1, 4)];
        let start = Y2024 + 69 * DAYS + 7 * HOUR;
        let rules = "EST5EDT,M3.2.0,M11.1.0";
        (data.times, data.types) = (vec![start], vec![1]);
        let zone = decode(&data.file(b'2', rules)).unwrap();
        // The footer's own change at the same instant is not repeated.
        let end = Y2024 + 307 * DAYS + 6 * HOUR;
        let all = zone.changes(0, Y2024 + 366 * DAYS);
        assert_eq!(all[..1], zone.explicit);
        assert_eq!((all.len(), all[1].at), (2, end));
        // Offset, flag and designation count, and so does the second.
        for footer in ["EDT4", "EST5", "EST5EDX,M3.2.0,M11.1.0"] {
            let error = decode(&data.file(b'2', footer)).unwrap_err();
            assert!(error.contains("last transition"), "{error}");
        }
        data.times = vec![start - 1];
        assert!(decode(&data.file(b'2', rules)).is_err());
        assert!(decode(&data.file(b'2', "")).is_ok());
    }

    #[test]
    fn extended_times_need_version_3() {
        for footer in [
            "AAA0BBB,J1/25,J99",
            "AAA0BBB,J1,J99/-1",
            "AAA0BBB,J1,J99/+1",
        ] {
            assert!(decode(&raw().file(b'2', footer)).is_err());
            assert!(decode(&raw().file(b'3', footer)).is_ok());
            assert!(decode(&raw().file(b'4', footer)).is_ok());
        }
        assert!(decode(&raw().file(b'2', "AAA0BBB,J1/24,J99")).is_ok());
    }

    #[test]
    fn odd_designations() {
        let name = |offset: i32, name: &[u8]| {
            let mut data = raw();
            data.kinds = vec![(offset, 0, 0)];
            data.names = name.to_vec();
            decode(&data.file(b'2', "")).unwrap().initial.name
        };
        assert_eq!(name(0, b"\0"), "");
        assert_eq!(name(0, b"LONGNAME\0"), "LONGNAME");
        assert_eq!(name(-36_000, b"A B\0"), "-10");
        assert_eq!(name(19_800, b"\xff\0"), "+0530");
        assert_eq!(name(-1, b"_\0"), "-000001");
        assert_eq!(name(0, b"_\0"), "+00");
    }

    #[test]
    fn malformed_blocks() {
        let edit = |change: fn(&mut Raw)| {
            let mut data = raw();
            data.names = b"UTC\0ZZZ\0".to_vec();
            data.kinds = vec![(0, 0, 0), (0, 1, 4)];
            (data.times, data.types) = (vec![1, 2], vec![1, 0]);
            (data.isstd, data.isut) = (vec![1, 0], vec![1, 0]);
            assert!(decode(&data.file(0, "")).is_ok());
            assert!(decode(&data.file(b'2', "")).is_ok());
            change(&mut data);
            data.error()
        };
        assert!(edit(|d| d.names.clear()).contains("charcnt"));
        assert!(edit(|d| d.kinds.clear()).contains("typecnt"));
        assert!(edit(|d| d.types[0] = 2).contains("type out of range"));
        assert!(edit(|d| d.kinds[1].2 = 8).contains("index out of range"));
        assert!(edit(|d| d.names[7] = b'Z').contains("NUL"));
        assert!(edit(|d| d.kinds[1].1 = 2).contains("isdst"));
        assert!(edit(|d| d.kinds[1].0 = i32::MIN).contains("utoff"));
        assert!(edit(|d| d.times[1] = 1).contains("ascending"));
        assert!(edit(|d| d.times[1] = -5).contains("ascending"));
        assert!(edit(|d| d.isstd.truncate(1)).contains("isstdcnt"));
        assert!(edit(|d| d.isut.push(0)).contains("isutcnt"));
        assert!(edit(|d| d.isstd[1] = 2).contains("not 0 or 1"));
        assert!(edit(|d| d.isut[1] = 2).contains("not 0 or 1"));
        assert!(edit(|d| d.isut[1] = 1).contains("without its standard"));
        assert!(edit(|d| d.isstd.clear()).contains("without its standard"));
    }

    #[test]
    fn malformed_files() {
        let good = octets(HONOLULU);
        let edit = |index: usize, value: u8| {
            let mut bytes = good.clone();
            bytes[index] = value;
            decode(&bytes)
        };
        assert!(edit(0, b't').is_err());
        for version in [1, b'0', b'1', b'5', 0xff] {
            assert!(edit(4, version).is_err());
        }
        // A version 1 file must stop after its data block.
        assert!(edit(4, 0).is_err());
        assert!(edit(150, b'F').is_err());
        assert!(edit(151, b'3').is_err());
        assert!(edit(322, b' ').is_err());
        assert!(edit(328, b' ').is_err());
        assert!(edit(325, 0).is_err());
        // Reserved octets and the version 1 data do not matter.
        assert!(edit(5, 1).is_ok());
        assert!(edit(44, 0x7f).is_ok());
        assert!(edit(72, 0xff).is_ok());
        // Counts far past the end.
        assert!(edit(32, 0xff).is_err());
        assert!(edit(179, 0xff).is_err());
    }

    #[test]
    fn every_prefix_and_suffix_is_refused() {
        for hex in [UTC, HONOLULU, JOHNSTON, JERUSALEM, LONDON] {
            let mut bytes = octets(hex);
            for length in 0..bytes.len() {
                assert!(read_file(&bytes[..length]).is_err());
                assert!(decode(&bytes[..length]).is_err());
            }
            for extra in [0, b'\n', b'A'] {
                bytes.push(extra);
                assert!(read_file(&bytes).is_err());
                bytes.pop();
            }
        }
    }

    #[test]
    fn no_single_octet_causes_a_panic() {
        for hex in [UTC, HONOLULU, JOHNSTON, JERUSALEM, LONDON] {
            let mut bytes = octets(hex);
            for index in 0..bytes.len() {
                let original = bytes[index];
                for value in 0..=255 {
                    bytes[index] = value;
                    if let Ok(zone) = decode(&bytes) {
                        zone.kind(i64::MIN);
                        zone.kind(i64::MAX);
                        zone.changes(Y2023, Y2024);
                    }
                }
                bytes[index] = original;
            }
        }
    }

    #[test]
    fn leap_second_records() {
        let check = |version: u8, leaps: &[(i64, i32)]| {
            let mut data = raw();
            data.leaps = leaps.to_vec();
            let bytes = data.file(version, "");
            // Well formed or not, they are never accepted.
            let error = decode(&bytes).unwrap_err();
            let structure = read_file(&bytes).is_ok();
            assert_eq!(structure, error.contains("leap-aware"));
            structure
        };
        // 1 July 1972 and 1 January 1973.
        let (first, second) = (78_796_800, 94_694_400);
        for version in [0, b'2', b'4'] {
            assert!(check(version, &[(first, 1), (second + 1, 2)]));
            // The second one deletes 23:59:59, so correction 0 is in force from
            // 00:00:00 on.
            assert!(check(version, &[(first, 1), (second, 0)]));
            // A deleted second first: 00:00:00 is then Unix leap time M - 1.
            assert!(check(version, &[(first - 1, -1)]));
            assert!(!check(version, &[(first, -1)]));
            assert!(!check(version, &[(first + 1, 1)]));
            assert!(!check(version, &[(first, 1), (second, 2)]));
            assert!(!check(version, &[(first, 1), (second + 1, 3)]));
            assert!(!check(version, &[(first, 1), (first, 2)]));
            assert!(!check(version, &[(first + 86_400, 1)]));
            assert!(!check(version, &[(-31_536_000, 1)]));
        }
        // Truncation and expiration need version 4.
        let truncated = [(1_483_228_826, 27)];
        let expiring = [(first, 1), (first + 12_345, 1)];
        for (version, allowed) in [(0, false), (b'2', false), (b'3', false), (b'4', true)] {
            assert_eq!(check(version, &truncated), allowed);
            assert_eq!(check(version, &expiring), allowed);
        }
        // Only the last record can be an expiration.
        let middle = [(first, 1), (first + 12_345, 1), (second + 1, 2)];
        assert!(!check(b'4', &middle));
    }
}
