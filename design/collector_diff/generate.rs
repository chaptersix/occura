//! Deterministic schedules, zones, policies and windows. Only the text of a
//! rule is made here. Nothing in this file calls either engine.

pub const DAY: i64 = 86_400;
pub const END: i64 = 3_652_059 * DAY;

/// Splitmix64, seeded per case so that one case can be replayed alone.
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64, case: u64) -> Self {
        let mut mixed = Self(seed);
        Self(mixed.next() ^ case.wrapping_mul(0xd134_2543_de82_ef95))
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A value from `low` through `high`.
    pub fn range(&mut self, low: i64, high: i64) -> i64 {
        assert!(low <= high, "{low} {high}");
        low + (self.next() % (high - low + 1) as u64) as i64
    }
    pub fn chance(&mut self, percent: i64) -> bool {
        self.range(1, 100) <= percent
    }
    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.range(0, from.len() as i64 - 1) as usize]
    }
    /// An index, with the given relative weights.
    pub fn weighted(&mut self, weights: &[i64]) -> usize {
        let mut at = self.range(0, weights.iter().sum::<i64>() - 1);
        for (i, w) in weights.iter().enumerate() {
            if at < *w {
                return i;
            }
            at -= w;
        }
        unreachable!()
    }
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}
fn month_length(y: i64, m: i64) -> i64 {
    match m {
        2 => 28 + i64::from(leap(y)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn year_start(y: i64) -> i64 {
    let n = y - 1;
    365 * n + n / 4 - n / 100 + n / 400
}
/// Days since 0001-01-01, a Monday.
pub fn day_of(y: i64, m: i64, d: i64) -> i64 {
    year_start(y) + (1..m).map(|m| month_length(y, m)).sum::<i64>() + d - 1
}
pub fn civil(day: i64) -> (i64, i64, i64) {
    let mut y = day / 366 + 1;
    while year_start(y + 1) <= day {
        y += 1;
    }
    let (mut m, mut rest) = (1, day - year_start(y));
    while rest >= month_length(y, m) {
        rest -= month_length(y, m);
        m += 1;
    }
    (y, m, rest + 1)
}
pub fn label(t: i64) -> String {
    let (y, m, d) = civil(t / DAY);
    let s = t % DAY;
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

#[derive(Clone, Debug)]
pub enum ZoneSpec {
    Utc,
    Iana(&'static str),
    /// Initial offset, then the instant and offset of each change.
    Table(i32, Vec<(i64, i32)>),
}
/// Indexes into the lists of gap and overlap choices.
#[derive(Clone, Copy, Debug)]
pub struct PolicySpec {
    pub gap: usize,
    pub overlap: usize,
    pub elapsed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BasisSpec {
    Utc,
    Zoned,
    Floating,
    Date,
}

/// Zones with the UTC hours of some of their changes, as YYYYMMDDHH.
pub const ZONES: &[(&str, &[i64])] = &[
    ("America/New_York", &[2024031007, 2024110306, 2025030907]),
    ("Australia/Lord_Howe", &[2024040615, 2024100515]),
    ("Pacific/Apia", &[2011123010]),
    ("Africa/Monrovia", &[1972010700]),
    ("Europe/Dublin", &[2024033101, 2024102701]),
    ("Africa/Casablanca", &[2024031002, 2024041402]),
    ("Antarctica/Troll", &[2024033101, 2024102701]),
    ("America/Caracas", &[2007120907, 2016050107]),
    ("Asia/Kathmandu", &[1985123118]),
    ("Pacific/Kiritimati", &[1994123110]),
    ("America/Juneau", &[1867101900]),
    ("Asia/Manila", &[1844123016]),
    ("America/Sao_Paulo", &[2018021802, 2018110403]),
    ("Asia/Pyongyang", &[2015081415, 2018050415]),
    ("Pacific/Kwajalein", &[1993082112]),
    ("Europe/London", &[1941050401, 1947041302, 2024102701]),
    ("Asia/Kolkata", &[1945101418]),
    ("Etc/UTC", &[]),
    ("Etc/GMT+12", &[]),
    ("Etc/GMT-14", &[]),
];

/// What a draft is meant to reach. The runner measures what it did reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    Ranked,
    Cycle,
    Uniform,
    Elapsed,
    General,
}

const FREQ: [&str; 7] = [
    "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
];
const WIDTH: [i64; 7] = [
    1,
    60,
    3600,
    DAY,
    7 * DAY,
    30 * DAY + 37_800,
    365 * DAY + 20_952,
];
const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

#[derive(Debug)]
pub struct Draft {
    pub profile: Profile,
    pub basis: BasisSpec,
    pub zone: ZoneSpec,
    pub policy: PolicySpec,
    /// Local label of DTSTART.
    pub start: i64,
    pub freq: usize,
    pub interval: i64,
    /// BY parts and WKST, each with a leading semicolon.
    pub parts: String,
    pub positions: Option<String>,
    pub wants_positions: bool,
    pub counted: bool,
    /// Average seconds between periods.
    pub stride: i64,
    /// Label near which the main windows lie.
    pub target: i64,
    pub change: Option<i64>,
}

fn hour_stamp(n: i64) -> i64 {
    day_of(n / 1_000_000, n / 10_000 % 100, n / 100 % 100) * DAY + n % 100 * 3600
}

fn clock(rng: &mut Rng) -> i64 {
    match rng.range(0, 5) {
        0 => 0,
        1 => rng.pick(&[1800, 3600, 4500, 5400, 7200, 8100, 9000, 10_800]),
        2 => rng.range(0, 23) * 3600,
        3 => rng.pick(&[DAY - 1, DAY - 1800, DAY / 2, 1]),
        4 => rng.range(0, 95) * 900,
        _ => rng.range(0, DAY - 1),
    }
}

fn join<T: ToString>(mut items: Vec<T>, rng: &mut Rng) -> String {
    for i in (1..items.len()).rev() {
        items.swap(i, rng.range(0, i as i64) as usize);
    }
    let text: Vec<_> = items.iter().map(T::to_string).collect();
    text.join(",")
}

/// `clock` is the time of day of DTSTART.
fn table(rng: &mut Rng, near: i64, clock: i64) -> ZoneSpec {
    const COMMON: [i64; 10] = [
        0, 3600, -3600, 20_700, -12_600, 43_200, -43_200, 50_400, 86_399, -86_399,
    ];
    let base = if rng.chance(75) {
        rng.pick(&COMMON)
    } else {
        rng.range(-86_399, 86_399)
    };
    let mut at = near + rng.range(-3 * DAY, 3 * DAY);
    if rng.chance(60) {
        // Put the clock of DTSTART inside a one-hour gap or fold.
        at = at / DAY * DAY + clock - base + rng.range(-3600, 3600);
    }
    let mut offset = base;
    let mut changes = Vec::new();
    for _ in 0..rng.pick(&[0, 0, 1, 1, 2, 3, 5]) {
        let step = match rng.range(0, 5) {
            0 => rng.pick(&[-DAY, DAY, -2 * DAY + 2, 2 * DAY - 2]),
            1 => rng.range(-7200, 7200),
            _ => rng.pick(&[-7200, -3600, -1800, 1800, 3600, 7200]),
        };
        // Keep one-hour changes visible at the edges of the offset range.
        offset = (offset + step).clamp(-86_399, 86_399);
        if (0..END).contains(&at) {
            changes.push((at, offset as i32));
        }
        at += 2 * DAY + rng.pick(&[0, 0, 1, DAY, 3 * DAY, 100 * DAY]) * rng.range(0, 2);
    }
    ZoneSpec::Table(base as i32, changes)
}

/// Monday-based weekday ordinals of a day, from both ends of its scope.
fn ordinals(day: i64, year: bool) -> (i64, i64) {
    let (y, m, d) = civil(day);
    let (left, right) = if year {
        (day - year_start(y), year_start(y + 1) - 1 - day)
    } else {
        (d - 1, month_length(y, m) - d)
    };
    (left / 7 + 1, -(right / 7 + 1))
}

fn week_number(day: i64, wkst: i64) -> i64 {
    let begin = |day: i64| day - (day - wkst).rem_euclid(7);
    let first = |y: i64| begin(year_start(y) + 3);
    let y = civil(day).0;
    let y = if begin(day) < first(y) {
        y - 1
    } else if y < 9999 && begin(day) >= first(y + 1) {
        y + 1
    } else {
        y
    };
    (begin(day) - first(y.max(1))) / 7 + 1
}

fn numbers(rng: &mut Rng, own: i64, low: i64, high: i64, most: i64) -> Vec<i64> {
    let mut out = vec![own];
    for _ in 0..rng.range(0, most) {
        out.push(rng.range(low, high));
    }
    out
}

struct Parts<'a> {
    rng: &'a mut Rng,
    text: String,
    start: i64,
    freq: usize,
    wkst: i64,
}
impl Parts<'_> {
    fn add(&mut self, name: &str, values: Vec<impl ToString>) {
        let values = join(values, self.rng);
        self.text += &format!(";{name}={values}");
    }
    fn hours(&mut self, most: i64) {
        let v = numbers(self.rng, self.start % DAY / 3600, 0, 23, most);
        self.add("BYHOUR", v);
    }
    fn minutes(&mut self, most: i64) {
        let v = numbers(self.rng, self.start / 60 % 60, 0, 59, most);
        self.add("BYMINUTE", v);
    }
    fn seconds(&mut self, most: i64) {
        let v = numbers(self.rng, self.start % 60, 0, 59, most);
        self.add("BYSECOND", v);
    }
    fn some_clocks(&mut self) {
        let mask = self.rng.pick(&[1, 1, 2, 4, 3, 7]);
        if mask & 1 != 0 {
            self.hours(2);
        }
        if mask & 2 != 0 {
            self.minutes(2);
        }
        if mask & 4 != 0 {
            self.seconds(2);
        }
    }
    fn months(&mut self) {
        let m = civil(self.start / DAY).1;
        let v = numbers(self.rng, m, 1, 12, 5);
        self.add("BYMONTH", v);
    }
    /// With `uniform`, days that every month has, counted from one end.
    fn month_days(&mut self, uniform: bool) {
        let (y, m, d) = civil(self.start / DAY);
        let back = d - month_length(y, m) - 1;
        let v = if uniform {
            if d <= 28 && (back < -28 || self.rng.chance(60)) {
                numbers(self.rng, d, 1, 28, 3)
            } else {
                numbers(self.rng, back.max(-28), -28, -1, 3)
            }
        } else {
            let own = if self.rng.chance(60) { d } else { back };
            let mut v = numbers(self.rng, own, 1, 31, 3);
            if self.rng.chance(40) {
                v.push(-self.rng.range(1, 31));
            }
            v
        };
        self.add("BYMONTHDAY", v);
    }
    fn weekdays(&mut self) {
        let own = self.start / DAY % 7;
        let v = numbers(self.rng, own, 0, 6, 4);
        self.add(
            "BYDAY",
            v.iter().map(|&w| WEEKDAYS[w as usize]).collect::<Vec<_>>(),
        );
    }
    fn ordinal_weekdays(&mut self, year: bool, uniform: bool) {
        let day = self.start / DAY;
        let (front, back) = ordinals(day, year);
        let most = if uniform {
            4
        } else if year {
            53
        } else {
            5
        };
        let forward = if uniform && (front > 4 || back < -4) {
            front <= 4
        } else {
            self.rng.chance(50)
        };
        let own = if forward { front } else { back };
        let mut v = vec![(own, day % 7)];
        for _ in 0..self.rng.range(0, 3) {
            let n = self.rng.range(1, most);
            let n = if uniform == forward || (!uniform && self.rng.chance(50)) {
                n
            } else {
                -n
            };
            v.push((n, self.rng.range(0, 6)));
        }
        if !uniform && self.rng.chance(25) {
            v.push((0, self.rng.range(0, 6)));
        }
        let v = v.iter().map(|&(n, w)| match n {
            0 => WEEKDAYS[w as usize].to_owned(),
            n => format!("{n}{}", WEEKDAYS[w as usize]),
        });
        self.add("BYDAY", v.collect());
    }
    fn year_days(&mut self) {
        let day = self.start / DAY;
        let y = civil(day).0;
        let own = if self.rng.chance(60) {
            day - year_start(y) + 1
        } else {
            day - year_start(y + 1)
        };
        let v = numbers(self.rng, own, 1, 366, 4);
        self.add("BYYEARDAY", v);
    }
    fn week_numbers(&mut self) {
        let own = week_number(self.start / DAY, self.wkst);
        let v = numbers(self.rng, own, 1, 53, 3);
        self.add("BYWEEKNO", v);
    }
    /// Parts under which every later period holds as many candidates.
    /// Returns whether BYSETPOS may follow.
    fn uniform(&mut self) -> bool {
        match self.freq {
            0..=2 => return false,
            3 => {
                if self.rng.chance(70) {
                    self.some_clocks();
                }
            }
            4 => {
                if self.rng.chance(75) {
                    self.weekdays();
                }
                if self.rng.chance(30) {
                    self.some_clocks();
                }
            }
            5 => {
                match self.rng.range(0, 3) {
                    0 => {}
                    1 => self.month_days(true),
                    2 => self.ordinal_weekdays(false, true),
                    // The number of plain weekdays in a month varies.
                    _ if self.rng.chance(15) => self.weekdays(),
                    _ => self.month_days(true),
                }
                if self.rng.chance(30) {
                    self.some_clocks();
                }
            }
            _ => {
                if self.rng.chance(40) {
                    self.some_clocks();
                }
            }
        }
        !self.text.is_empty()
    }
    /// Filters for a rule faster than daily.
    fn filters(&mut self, elapsed: bool) {
        let choices = self.rng.range(1, 2);
        let mut used = [false; 7];
        for _ in 0..choices {
            // Selective filters make long scans, so prefer the fine ones.
            let i = match self.freq {
                0 => self.rng.weighted(&[2, 6, 12, 1, 1, 1, 0]),
                1 => self.rng.weighted(&[5, 12, 4, 2, 1, 1, 1]),
                _ => self.rng.weighted(&[10, 3, 3, 5, 2, 3, 2]),
            };
            let finer = (i == 1 && self.freq > 1) || (i == 2 && self.freq > 0);
            if used[i] || (elapsed && finer && !self.rng.chance(4)) {
                continue;
            }
            used[i] = true;
            match i {
                0 => self.hours(8),
                1 => self.minutes(if finer { 2 } else { 8 }),
                2 => self.seconds(if finer { 2 } else { 8 }),
                3 => self.weekdays(),
                4 => self.months(),
                5 => self.month_days(false),
                _ => self.year_days(),
            }
        }
    }
    fn general(&mut self) {
        if self.freq < 3 {
            if self.rng.chance(75) {
                self.filters(false);
            }
            return;
        }
        match (self.freq, self.rng.range(0, 9)) {
            (_, 0) => {}
            (_, 1) => self.months(),
            (3 | 5 | 6, 2) => self.month_days(false),
            (_, 3) => self.weekdays(),
            (5, 4..=6) => self.ordinal_weekdays(false, false),
            (6, 4) => self.ordinal_weekdays(true, false),
            (6, 5) => {
                self.months();
                self.ordinal_weekdays(false, false);
            }
            (6, 6) => self.year_days(),
            (6, 7) => {
                self.week_numbers();
                if self.rng.chance(50) {
                    self.weekdays();
                }
            }
            (3 | 5 | 6, 8) => {
                self.month_days(false);
                self.weekdays();
            }
            (_, 9) => {
                self.months();
                self.weekdays();
            }
            _ => self.weekdays(),
        }
        if self.rng.chance(35) {
            self.some_clocks();
        }
    }
}

/// `longest` is the scan that the runner allows for each frequency.
pub fn draw(rng: &mut Rng, longest: &[usize; 7]) -> Draft {
    use Profile::*;
    let profile = [Ranked, Cycle, Uniform, Elapsed, General][rng.weighted(&[12, 15, 30, 13, 30])];
    let freq = match profile {
        Ranked => rng.range(0, 4),
        Cycle => 3,
        Uniform => rng.pick(&[0, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6]),
        Elapsed => rng.pick(&[0, 1, 1, 2, 2]),
        General => rng.range(0, 6),
    } as usize;
    let place = match profile {
        Ranked => 0,
        Cycle | Uniform => rng.weighted(&[35, 60, 5]),
        Elapsed => 1 + rng.weighted(&[70, 30]),
        General => rng.weighted(&[20, 50, 30]),
    };
    let basis = match place {
        0 => BasisSpec::Utc,
        _ if freq >= 3 && rng.chance(12) => BasisSpec::Date,
        _ if rng.chance(20) => BasisSpec::Floating,
        _ => BasisSpec::Zoned,
    };
    let policy = match profile {
        Cycle | Uniform if rng.chance(88) => PolicySpec {
            gap: 1,
            overlap: 0,
            elapsed: false,
        },
        Elapsed if rng.chance(75) => PolicySpec {
            gap: rng.pick(&[1, 2, 3]),
            overlap: rng.pick(&[0, 1]),
            elapsed: true,
        },
        _ => PolicySpec {
            gap: rng.pick(&[0, 1, 2, 3, 4, 4]),
            overlap: rng.pick(&[0, 1, 2, 2, 3, 4, 4]),
            elapsed: profile == Elapsed || rng.chance(10),
        },
    };
    let interval = match rng.weighted(&[55, 33, 9, 3]) {
        0 => 1,
        1 => rng.range(2, 7),
        2 => rng.range(8, 100),
        _ => rng.pick(&[366, 1440, 86_400, 100_000, 1 << 24, 2_147_483_647]),
    };
    let stride = WIDTH[freq] * interval;

    // Zone and, for most zoned cases, a change near which to query.
    let mut change = None;
    let iana = rng.pick(ZONES);
    if place == 1 && !iana.1.is_empty() && rng.chance(65) {
        change = Some(hour_stamp(rng.pick(iana.1)));
    } else if place == 2 && rng.chance(80) {
        let at = day_of(rng.range(1990, 2030), 1, 1) + rng.range(0, 364);
        change = Some(at * DAY + rng.range(0, 23) * 3600);
    }
    let counted = match profile {
        Cycle | Uniform => rng.chance(96),
        _ => rng.chance(50),
    };
    // Periods from DTSTART to the main windows. A scan has to stay short.
    let skips = matches!(profile, Ranked | Cycle | Uniform | Elapsed) || !counted;
    let mut ahead = match rng.weighted(&[30, 40, 18, 12]) {
        0 => rng.range(0, 6),
        1 => rng.range(5, 60),
        2 => rng.range(60, 400),
        _ if skips => rng.pick(&[1000, 30_000, 1_000_000, 60_000_000]) + rng.range(0, 5000),
        _ => rng.range(400, 1200),
    };
    if !skips && ahead >= longest[freq] as i64 {
        ahead = rng.range(0, longest[freq] as i64 - 1);
    }
    let mut start = if let Some(at) = change {
        let near = at + rng.range(-DAY, DAY);
        ahead = ahead.min(near / stride);
        near - ahead * stride
    } else {
        let day = match rng.weighted(&[9, 5, 9, 4, 45, 28]) {
            0 => rng.range(0, 3),
            1 => rng.range(0, 800),
            2 => END / DAY - 1 - rng.range(0, 3000),
            3 => END / DAY - 1 - rng.range(0, 10),
            4 => day_of(rng.range(1950, 2050), 1, 1) + rng.range(0, 364),
            _ => rng.range(0, END / DAY - 1),
        };
        day * DAY
    };
    start = start.clamp(0, END - 1);
    if freq >= 3 || rng.chance(60) {
        start = start / DAY * DAY + clock(rng);
    }
    // Move some starts to a day that not every month or year has.
    let (y, m, _) = civil(start / DAY);
    match rng.range(0, 99) {
        0..=5 if y > 4 && change.is_none() => {
            let y = (y / 4 * 4..).step_by(4).find(|&y| leap(y)).unwrap();
            if y <= 9999 {
                start = day_of(y, 2, 29) * DAY + start % DAY;
            }
        }
        6..=15 => {
            let d = rng.range(29, 31).min(month_length(y, m));
            start = day_of(y, m, d) * DAY + start % DAY;
        }
        _ => {}
    }
    if basis == BasisSpec::Date {
        start = start / DAY * DAY;
    }
    let zone = match place {
        0 => ZoneSpec::Utc,
        1 => ZoneSpec::Iana(iana.0),
        _ => {
            let far = start.saturating_add(ahead.saturating_mul(stride));
            table(rng, change.unwrap_or(far.min(END - 1)), start % DAY)
        }
    };
    if let ZoneSpec::Table(_, changes) = &zone {
        change = changes.first().map(|c| c.0);
    }
    let wkst = if rng.chance(30) { rng.range(0, 6) } else { 0 };
    let mut parts = Parts {
        rng,
        text: String::new(),
        start,
        freq,
        wkst,
    };
    let wants_positions = match profile {
        Ranked => false,
        Cycle => {
            parts.weekdays();
            false
        }
        Uniform => {
            let some = parts.uniform();
            some && parts.rng.chance(25)
        }
        Elapsed => {
            if parts.rng.chance(50) {
                parts.filters(true);
            }
            false
        }
        General => {
            parts.general();
            !parts.text.is_empty() && parts.rng.chance(30)
        }
    };
    let mut parts = parts.text;
    if wkst != 0 || rng.chance(5) {
        parts += &format!(";WKST={}", WEEKDAYS[wkst as usize]);
    }
    let room = (END - 1 - start) / stride;
    if ahead > room {
        ahead = rng.range(0, room);
    }
    Draft {
        profile,
        basis,
        zone,
        policy,
        start,
        freq,
        interval,
        parts,
        positions: None,
        wants_positions,
        counted,
        stride,
        target: start + ahead * stride,
        change,
    }
}

impl Draft {
    fn line(&self, name: &str, values: &[i64]) -> String {
        let (tag, end) = match self.basis {
            BasisSpec::Utc => ("", "Z"),
            BasisSpec::Zoned => (";TZID=", ""),
            BasisSpec::Floating => ("", ""),
            BasisSpec::Date => (";VALUE=DATE", ""),
        };
        let id = if self.basis == BasisSpec::Zoned {
            self.zone_name()
        } else {
            ""
        };
        let values: Vec<_> = values
            .iter()
            .map(|&t| match self.basis {
                BasisSpec::Date => label(t)[..8].to_owned(),
                _ => label(t) + end,
            })
            .collect();
        format!("{name}{tag}{id}:{}\n", values.join(","))
    }
    pub fn zone_name(&self) -> &'static str {
        match self.zone {
            ZoneSpec::Iana(name) => name,
            _ => "Test/Zone",
        }
    }
    /// The RRULE value without COUNT or UNTIL.
    pub fn rule(&self) -> String {
        let mut text = format!("FREQ={}", FREQ[self.freq]);
        if self.interval != 1 {
            text += &format!(";INTERVAL={}", self.interval);
        }
        text += &self.parts;
        if let Some(p) = &self.positions {
            text += &format!(";BYSETPOS={p}");
        }
        text
    }
    /// The fragment. `end` is a COUNT or UNTIL part, or empty.
    pub fn text(&self, rule: Option<&str>, end: &str, add: &[i64], remove: &[i64]) -> String {
        let mut text = self.line("DTSTART", &[self.start]);
        if let Some(rule) = rule {
            text += &format!("RRULE:{rule}{end}\n");
        }
        if !add.is_empty() {
            text += &self.line("RDATE", add);
        }
        if !remove.is_empty() {
            text += &self.line("EXDATE", remove);
        }
        text
    }
    /// UNTIL in the basis that this DTSTART requires.
    pub fn until(&self, t: i64) -> String {
        let t = label(t.clamp(0, END - 1));
        match self.basis {
            BasisSpec::Utc | BasisSpec::Zoned => format!(";UNTIL={t}Z"),
            BasisSpec::Floating => format!(";UNTIL={t}"),
            BasisSpec::Date => format!(";UNTIL={}", &t[..8]),
        }
    }
    /// An instant within a few hours of the change, for the end of a rule.
    pub fn near_change(&self, rng: &mut Rng) -> Option<i64> {
        let at = self.change.filter(|_| rng.chance(35))?;
        Some(at + rng.pick(&[-7200, -3600, -1800, -1, 0, 1, 900, 1800, 3600, 5400, 7200]))
    }
    /// Explicit dates: likely rule labels, near misses and unrelated ones.
    /// `items` are instants of the rule near the target.
    pub fn dates(&self, rng: &mut Rng, items: &[i64]) -> Vec<i64> {
        let mut out = Vec::new();
        for _ in 0..rng.pick(&[1, 1, 2, 3, 6]) {
            let t = match rng.range(0, 5) {
                0 => self.start,
                1 | 2 if self.freq < 5 => {
                    let k = (self.target - self.start) / self.stride;
                    self.start + (k + rng.range(-3, 8)).max(0) * self.stride
                }
                1..=3 if !items.is_empty() => {
                    let t = rng.pick(items);
                    match self.zone {
                        ZoneSpec::Utc => t,
                        _ => (t / DAY + rng.range(-1, 1)) * DAY + self.start % DAY,
                    }
                }
                4 => self.target + rng.range(-3 * DAY, 3 * DAY),
                _ => self.target + rng.range(-1, 5) * self.stride + rng.range(-1, 1),
            };
            out.push(t.clamp(0, END - 1));
        }
        out
    }
    /// A window of instants. `items` are instants of the rule, in order.
    pub fn window(&self, rng: &mut Rng, items: &[i64]) -> (i64, i64) {
        let item = |rng: &mut Rng, from: i64| {
            if items.is_empty() {
                from + rng.range(-DAY, DAY)
            } else {
                rng.pick(items) + rng.pick(&[-1, 0, 0, 1])
            }
        };
        let width = |rng: &mut Rng| match rng.range(0, 5) {
            0 => rng.range(1, 3 * DAY),
            1 => rng.pick(&[1, 2, 60, 3600, DAY]),
            _ => self.stride * rng.range(1, 12) + rng.range(-1, 1),
        };
        let (lo, hi) = match rng.weighted(&[36, 13, 21, 8, 5, 4, 7, 6]) {
            0 => {
                let lo = item(rng, self.target);
                (lo, lo + width(rng))
            }
            1 => {
                let lo = self.start + rng.range(-DAY, DAY) * rng.range(0, 1);
                (lo, lo + width(rng))
            }
            2 => {
                let at = self.change.unwrap_or(self.target);
                let mut edge = |far| match rng.range(0, 2) {
                    0 => at + rng.pick(&[-5400, -3600, -1800, -1, 0, 1, 1800, 3600, 5400]),
                    1 => at + rng.range(-7200, 7200),
                    _ => at + far * rng.range(1, 3 * DAY),
                };
                let (a, b) = (edge(-1), edge(1));
                (a.min(b), a.max(b))
            }
            3 => {
                let lo = item(rng, self.target);
                (lo, lo + 1)
            }
            4 => {
                let lo = item(rng, self.target);
                (lo, lo - rng.pick(&[0, 0, 1, DAY]))
            }
            5 => (0, item(rng, self.target)),
            6 => (item(rng, self.target), END),
            _ => {
                let hi = END - rng.pick(&[0, 1, 2, DAY, DAY + 1]);
                (hi - width(rng), hi)
            }
        };
        (lo.clamp(0, END), hi.clamp(0, END))
    }
}
