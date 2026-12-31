use arrow_array::{cast::AsArray, types::*, Array};
use arrow_schema::{ArrowError, DataType, TimeUnit};
use occura_host::Stop;
use std::fmt;

/// Why a call has no result. A row that fails is not an error: it has the
/// status of the failure.
#[derive(Debug)]
pub enum Error {
    /// The columns do not fit together, or one has a type that is not read.
    Input(String),
    /// From the host API.
    Host(Stop),
    /// From Arrow, such as more items than a list column can hold.
    Arrow(ArrowError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(text) => f.write_str(text),
            Self::Host(stop) => stop.fmt(f),
            Self::Arrow(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<Stop> for Error {
    fn from(stop: Stop) -> Self {
        Self::Host(stop)
    }
}

impl From<ArrowError> for Error {
    fn from(error: ArrowError) -> Self {
        Self::Arrow(error)
    }
}

/// The strings of a column of any of the three UTF-8 types of Arrow.
fn strings<'a>(name: &str, array: &'a dyn Array) -> Result<Vec<Option<&'a str>>, Error> {
    Ok(match array.data_type() {
        DataType::Utf8 => array.as_string::<i32>().iter().collect(),
        DataType::LargeUtf8 => array.as_string::<i64>().iter().collect(),
        DataType::Utf8View => array.as_string_view().iter().collect(),
        DataType::Null => vec![None; array.len()],
        other => {
            let text = format!("{name} has type {other}, not a string type");
            return Err(Error::Input(text));
        }
    })
}

/// The arguments of `open`, one row per schedule. A null `format` or `text`
/// makes every result of the row null. A null in another column is an absent
/// argument.
#[derive(Debug, Clone)]
pub struct Schedules<'a> {
    pub(crate) format: Vec<&'a str>,
    pub(crate) text: Vec<&'a str>,
    pub(crate) start: Vec<Option<&'a str>>,
    pub(crate) zone: Vec<Option<&'a str>>,
    pub(crate) policy: Vec<Option<&'a str>>,
    pub(crate) length: Vec<Option<&'a str>>,
    /// Whether the row has a format and a text.
    pub(crate) valid: Vec<bool>,
}

impl<'a> Schedules<'a> {
    /// Rows with a format and a text, and no other argument.
    pub fn new(format: &'a dyn Array, text: &'a dyn Array) -> Result<Self, Error> {
        let (format, text) = (strings("format", format)?, strings("text", text)?);
        if format.len() != text.len() {
            return Err(Error::Input("format and text differ in length".into()));
        }
        let rows = format.iter().zip(&text);
        let valid = rows.map(|(f, t)| f.is_some() && t.is_some()).collect();
        let n = text.len();
        Ok(Self {
            format: format.into_iter().map(Option::unwrap_or_default).collect(),
            text: text.into_iter().map(Option::unwrap_or_default).collect(),
            start: vec![None; n],
            zone: vec![None; n],
            policy: vec![None; n],
            length: vec![None; n],
            valid,
        })
    }

    fn optional(&self, name: &str, array: &'a dyn Array) -> Result<Vec<Option<&'a str>>, Error> {
        if array.len() != self.text.len() {
            return Err(Error::Input(format!("{name} and text differ in length")));
        }
        strings(name, array)
    }

    /// The same rows with a `start` for `rrule-value`.
    pub fn start(mut self, array: &'a dyn Array) -> Result<Self, Error> {
        self.start = self.optional("start", array)?;
        Ok(self)
    }

    /// The same rows with a zone.
    pub fn zone(mut self, array: &'a dyn Array) -> Result<Self, Error> {
        self.zone = self.optional("zone", array)?;
        Ok(self)
    }

    /// The same rows with a policy.
    pub fn policy(mut self, array: &'a dyn Array) -> Result<Self, Error> {
        self.policy = self.optional("policy", array)?;
        Ok(self)
    }

    /// The same rows with a length.
    pub fn length(mut self, array: &'a dyn Array) -> Result<Self, Error> {
        self.length = self.optional("length", array)?;
        Ok(self)
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// The instants after which `next` looks.
#[derive(Debug, Clone, Copy)]
pub enum Cursors<'a> {
    /// Unix seconds, for every row.
    All(i64),
    /// One per row: a timestamp of any unit, or int64 Unix seconds. A null
    /// makes every result of the row null.
    Each(&'a dyn Array),
}

/// The seconds of each row, or None for a null.
pub(crate) fn seconds(array: &dyn Array) -> Result<Vec<Option<i64>>, Error> {
    fn whole<T: ArrowPrimitiveType<Native = i64>>(
        array: &dyn Array,
        per_second: i64,
    ) -> Result<Vec<Option<i64>>, Error> {
        let values = array.as_primitive::<T>().iter();
        let values = values.map(|value| match value {
            Some(value) if value % per_second != 0 => Err(Error::Input(
                "a cursor has a fraction of a second".to_string(),
            )),
            value => Ok(value.map(|value| value / per_second)),
        });
        values.collect()
    }
    match array.data_type() {
        DataType::Int64 => whole::<Int64Type>(array, 1),
        DataType::Timestamp(TimeUnit::Second, _) => whole::<TimestampSecondType>(array, 1),
        DataType::Timestamp(TimeUnit::Millisecond, _) => {
            whole::<TimestampMillisecondType>(array, 1_000)
        }
        DataType::Timestamp(TimeUnit::Microsecond, _) => {
            whole::<TimestampMicrosecondType>(array, 1_000_000)
        }
        DataType::Timestamp(TimeUnit::Nanosecond, _) => {
            whole::<TimestampNanosecondType>(array, 1_000_000_000)
        }
        other => Err(Error::Input(format!(
            "a cursor column has type {other}, not a timestamp or int64"
        ))),
    }
}
