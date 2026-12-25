//! What the functions share: argument vectors as batch columns, and statuses
//! as text.
use duckdb_neo::{
    Result,
    data_chunk::VectorCollection,
    signature::{FunctionParameter, SignatureBuilder},
    types::TimestampTzValue,
};
use occura_host::{Format, Handle, NamedPolicy, Rows, Status, Stop, open};

const MICROS: i64 = 1_000_000;
/// The effort of each row unless the caller gives one.
pub const EFFORT: u32 = 100_000;

/// The least whole second that is not before `t`.
pub fn ceil(t: TimestampTzValue) -> i64 {
    // Not -floor(-t), which overflows for -infinity.
    t.0.div_euclid(MICROS) + i64::from(t.0.rem_euclid(MICROS) != 0)
}

/// The last whole second that is not after `t`.
pub fn floor(t: TimestampTzValue) -> i64 {
    t.0.div_euclid(MICROS)
}

/// An instant of Occura, which is in years 1 through 9999.
pub fn timestamp(unix: i64) -> TimestampTzValue {
    TimestampTzValue(unix * MICROS)
}

/// The optional arguments, which every function takes last.
pub fn options(signature: SignatureBuilder) -> SignatureBuilder {
    let name = |n| FunctionParameter::new::<String>(n).default_value(None::<String>);
    signature
        .param(name("zone"))
        .param(name("dtstart"))
        .param(name("policy"))
        .param(FunctionParameter::with_default("effort", EFFORT))
}

/// The rows of a chunk that have every required argument, as batch columns.
/// The others are SQL NULL in and SQL NULL out.
#[derive(Default)]
pub struct Columns<'a> {
    /// The row of the chunk that each entry of the columns comes from.
    pub row: Vec<usize>,
    pub format: Vec<&'a str>,
    pub text: Vec<&'a str>,
    pub start: Vec<Option<&'a str>>,
    pub zone: Vec<Option<&'a str>>,
    pub policy: Vec<Option<&'a str>>,
    /// The functions take no lengths, so every row has none.
    pub length: Vec<Option<&'a str>>,
}

impl<'a> Columns<'a> {
    /// Read `format` and `text` from the first two arguments and `zone`,
    /// `dtstart` and `policy` from those at `options`.
    pub fn read(
        input: &'a VectorCollection,
        options: usize,
        complete: impl Fn(usize) -> bool,
    ) -> Result<Self> {
        let n = input.row_count()?;
        let text = |i| input.get_vector_at::<String>(i)?.reader();
        let (format, rule) = (text(0)?, text(1)?);
        let (zone, start, policy) = (text(options)?, text(options + 1)?, text(options + 2)?);
        let mut out = Self::default();
        for i in 0..n {
            let (Some(f), Some(t)) = (format.get(i)?, rule.get(i)?) else {
                continue;
            };
            if !complete(i) {
                continue;
            }
            out.row.push(i);
            out.format.push(f);
            out.text.push(t);
            out.start.push(start.get(i)?);
            out.zone.push(zone.get(i)?);
            out.policy.push(policy.get(i)?);
            out.length.push(None);
        }
        Ok(out)
    }

    pub fn rows(&self) -> Rows<'_> {
        Rows::new(
            &self.format,
            &self.text,
            &self.start,
            &self.zone,
            &self.policy,
            &self.length,
        )
        .expect("the columns have one length")
    }

    /// The text for a row that was refused. A batch reports codes only, so
    /// this opens the row again and repeats its query.
    pub fn message<T>(
        &self,
        i: usize,
        query: impl FnOnce(&Handle) -> std::result::Result<T, Stop>,
    ) -> Option<String> {
        let single = || {
            let format = Format::from_name(self.format[i])?;
            let policy = self.policy[i].map(NamedPolicy::from_name).transpose()?;
            query(&open(
                format,
                self.text[i],
                self.start[i],
                self.zone[i],
                policy,
                None,
            )?)
        };
        single().err().map(|stop: Stop| stop.to_string())
    }
}

/// The name of a status code.
pub fn status(code: u32) -> &'static str {
    let known = Status::ALL.iter().find(|s| s.code() == code);
    known.map_or("unknown", |s| s.name())
}

/// The end of the run of equal values that starts at `from`. A batch call has
/// one window and one effort for all its rows, and a chunk need not.
pub fn run<T: PartialEq>(from: usize, n: usize, value: impl Fn(usize) -> T) -> usize {
    let first = value(from);
    (from + 1..n).find(|&i| value(i) != first).unwrap_or(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_around_an_instant() {
        let both = |t| (floor(TimestampTzValue(t)), ceil(TimestampTzValue(t)));
        assert_eq!(both(1_500_000), (1, 2));
        assert_eq!(both(2_000_000), (2, 2));
        assert_eq!(both(-1), (-1, 0));
        assert_eq!(both(-1_000_000), (-1, -1));
        both(i64::MIN);
        both(i64::MAX);
    }

    #[test]
    fn runs() {
        let v = [1, 1, 2, 2, 2, 1];
        assert_eq!(run(0, 6, |i| v[i]), 2);
        assert_eq!(run(2, 6, |i| v[i]), 5);
        assert_eq!(run(5, 6, |i| v[i]), 6);
    }
}
