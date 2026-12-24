//! Octets to content lines, and a content line to its name, parameters and
//! value.
use super::{Error, Fault, Line, Lines, Reason};
use alloc::{borrow::Cow, string::String, vec::Vec};
use core::mem;

const PARAMETERS: usize = 64;

/// A control character of the RFC. HTAB is none.
fn control(octet: u8) -> bool {
    octet.is_ascii_control() && octet != b'\t'
}

/// Cuts octets into content lines and unfolds them.
///
/// Every octet goes into one buffer as it is read, so a line that turns out to
/// be folded is not read again.
#[derive(Debug, Clone)]
pub(super) struct Lexer<'a> {
    rest: &'a [u8],
    /// The number of the physical line where `rest` begins.
    number: usize,
    line: Vec<u8>,
    examined: usize,
}

/// Where a content line was, with its text left in the lexer.
pub(super) struct Head<'a> {
    pub number: usize,
    /// It contains a control character.
    pub control: bool,
    /// The input from the beginning of the line.
    pub from: &'a [u8],
}

impl<'a> Lexer<'a> {
    pub(super) fn new(rest: &'a [u8], number: usize) -> Self {
        Self {
            rest,
            number,
            line: Vec::new(),
            examined: 0,
        }
    }
    /// The next content line that is not empty.
    pub(super) fn advance(&mut self) -> Option<Head<'a>> {
        while !self.rest.is_empty() {
            let (from, number) = (self.rest, self.number);
            self.line.clear();
            let mut controls = self.physical();
            // A blank in front continues the line and is not part of it.
            while let Some((&first, tail)) = self.rest.split_first() {
                self.examined = self.examined.saturating_add(1);
                if !matches!(first, b' ' | b'\t') {
                    break;
                }
                self.rest = tail;
                controls |= self.physical();
            }
            if !self.line.is_empty() {
                return Some(Head {
                    number,
                    control: controls,
                    from,
                });
            }
        }
        None
    }
    /// Move one physical line without its end to the buffer. Whether it has a
    /// control character.
    fn physical(&mut self) -> bool {
        let mut octets = self.rest.iter();
        let (mut found, mut held, mut ended) = (false, false, false);
        for &octet in octets.by_ref() {
            if octet == b'\n' {
                ended = true;
                break;
            }
            // Only a CR directly in front of the LF belongs to the line end.
            found |= held;
            held = octet == b'\r';
            found |= !held && control(octet);
            self.line.push(octet);
        }
        if held && ended {
            self.line.pop();
        }
        let rest = octets.as_slice();
        let read = self.rest.len().saturating_sub(rest.len());
        self.examined = self.examined.saturating_add(read);
        self.rest = rest;
        self.number = self.number.saturating_add(1);
        found || (held && !ended)
    }
    /// The content line last found.
    pub(super) fn line(&self) -> &[u8] {
        &self.line
    }
    /// The input after that line and the number of its first line.
    pub(super) fn after(&self) -> (&'a [u8], usize) {
        (self.rest, self.number)
    }
    pub(super) fn examined(&self) -> usize {
        self.examined
    }
}

impl Iterator for Lines<'_> {
    type Item = Result<Line, Fault>;
    fn next(&mut self) -> Option<Self::Item> {
        while let Some(head) = self.lexer.advance() {
            let text = String::from_utf8(mem::take(&mut self.lexer.line));
            if let Ok(text) = &text {
                let (name, stop) = Scanner::new(text.as_bytes()).name();
                if matches!(stop, Some(b':')) && matches!(name.key, BEGIN | END) {
                    // Reading found that these nest.
                    self.open = match name.key {
                        BEGIN => self.open.saturating_add(1),
                        _ => self.open.saturating_sub(1),
                    };
                    continue;
                }
            }
            if self.open == 0 {
                let number = head.number;
                return Some(match text {
                    Ok(text) => Ok(Line { number, text }),
                    Err(_) => Err(Fault::new(Error::Invalid(Reason::ContentLine), number)),
                });
            }
        }
        None
    }
}

// ---- names ----

pub(super) const BEGIN: u128 = key("BEGIN");
pub(super) const END: u128 = key("END");

/// A name in capitals, 16 of its octets in one number. Every name that the
/// profile gives a meaning is shorter. A longer one is 0, which is no name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Name {
    pub key: u128,
    pub len: usize,
}

impl Name {
    /// Add one octet, unless it is none of a name.
    pub(super) fn push(&mut self, octet: u8) -> bool {
        let fits = octet.is_ascii_alphanumeric() || octet == b'-';
        if fits {
            self.key = if self.len < 16 {
                self.key.wrapping_shl(8) | u128::from(octet.to_ascii_uppercase())
            } else {
                0
            };
            self.len = self.len.saturating_add(1);
        }
        fits
    }
}

/// The key of a name of at most 16 capital letters.
pub(super) const fn key(name: &str) -> u128 {
    let mut rest = name.as_bytes();
    let mut key = 0u128;
    while let [first, tail @ ..] = rest {
        key = key.wrapping_shl(8) | *first as u128;
        rest = tail;
    }
    key
}

// ---- parameters ----

/// Reads a content line from left to right, each octet once.
pub(super) struct Scanner<'t> {
    octets: &'t [u8],
    /// The octets read so far, which is also how many were examined.
    at: usize,
    /// Those that were read again, to decode or to compare them.
    again: usize,
}

/// One value of a parameter, without its quotes.
struct Piece<'t> {
    text: &'t str,
    /// It contains `^`.
    escaped: bool,
    /// What follows it.
    stop: Option<u8>,
}

/// What a property reads of its parameters.
pub(super) struct Reads {
    pub tzid: bool,
    pub types: &'static [&'static str],
}

/// The parameters that a property reads, decoded.
#[derive(Debug, Default)]
pub(super) struct Parameters<'t> {
    pub value: Option<Cow<'t, str>>,
    pub tzid: Option<Cow<'t, str>>,
}

impl<'t> Scanner<'t> {
    pub(super) fn new(octets: &'t [u8]) -> Self {
        Self {
            octets,
            at: 0,
            again: 0,
        }
    }
    pub(super) fn examined(&self) -> usize {
        self.at.saturating_add(self.again)
    }
    /// Octets of the line were read again.
    pub(super) fn reread(&mut self, octets: usize) {
        self.again = self.again.saturating_add(octets);
    }
    fn take(&mut self) -> Option<u8> {
        let octet = self.octets.get(self.at).copied()?;
        self.at = self.at.saturating_add(1);
        Some(octet)
    }
    /// What has not been read.
    pub(super) fn rest(&self) -> &'t [u8] {
        self.octets.get(self.at..).unwrap_or_default()
    }
    /// The longest name here, and the octet after it.
    pub(super) fn name(&mut self) -> (Name, Option<u8>) {
        let mut name = Name::default();
        loop {
            match self.take() {
                Some(octet) if name.push(octet) => {}
                stop => return (name, stop),
            }
        }
    }
    /// One quoted or plain value. `text` is the line.
    fn piece(&mut self, text: &'t str) -> Result<Piece<'t>, Error> {
        const QUOTES: Error = Error::Invalid(Reason::ParameterQuotes);
        let mut from = self.at;
        let mut escaped = false;
        let mut next = self.take();
        let to;
        if next == Some(b'"') {
            from = self.at;
            loop {
                match self.take() {
                    None => return Err(QUOTES),
                    Some(b'"') => break,
                    Some(octet) => escaped |= octet == b'^',
                }
            }
            to = self.at.saturating_sub(1);
            next = self.take();
            if !matches!(next, None | Some(b',' | b';' | b':')) {
                return Err(QUOTES);
            }
        } else {
            while let Some(octet) = next {
                match octet {
                    b',' | b';' | b':' => break,
                    b'"' => return Err(QUOTES),
                    _ => escaped |= octet == b'^',
                }
                next = self.take();
            }
            to = self.at.saturating_sub(usize::from(next.is_some()));
        }
        Ok(Piece {
            text: text.get(from..to).unwrap_or_default(),
            escaped,
            stop: next,
        })
    }
    /// Read the parameters after a name, up to the `:` in front of the value.
    /// `stop` is the octet after the name and `text` the line.
    pub(super) fn parameters(
        &mut self,
        mut stop: Option<u8>,
        text: &'t str,
        reads: &Reads,
    ) -> Result<Parameters<'t>, Error> {
        const TZID: u128 = key("TZID");
        const VALUE: u128 = key("VALUE");
        let mut found = Parameters::default();
        let mut count = 0usize;
        while stop == Some(b';') {
            if count == PARAMETERS {
                return Err(Error::InputLimit);
            }
            count = count.saturating_add(1);
            let (name, after) = self.name();
            if name.len == 0 || after != Some(b'=') {
                return Err(Error::Invalid(Reason::Parameter));
            }
            let piece = self.piece(text)?;
            stop = piece.stop;
            let several = stop == Some(b',');
            while stop == Some(b',') {
                stop = self.piece(text)?.stop;
            }
            let slot = match name.key {
                VALUE => &mut found.value,
                TZID if reads.tzid => &mut found.tzid,
                _ => continue,
            };
            if slot.is_some() {
                return Err(Error::Invalid(Reason::DuplicateParameter));
            }
            if several {
                return Err(Error::Invalid(Reason::Parameter));
            }
            if piece.text.is_empty() {
                return Err(Error::Invalid(Reason::EmptyParameter));
            }
            // The line has no control character, and the value no quote, unless
            // an escape stands for one.
            let (value, special) = if piece.escaped {
                self.reread(piece.text.len());
                decode(piece.text)
            } else {
                (Cow::Borrowed(piece.text), false)
            };
            if name.key == TZID && special {
                return Err(Error::Invalid(Reason::Tzid));
            }
            if name.key == VALUE {
                let same = |known: &&str| known.eq_ignore_ascii_case(&value);
                let sized = reads.types.iter().filter(|t| t.len() == value.len());
                let compared = sized.clone().count().saturating_mul(value.len());
                self.reread(compared);
                if !sized.clone().any(same) {
                    return Err(Error::Unsupported(Reason::ValueType));
                }
            }
            *slot = Some(value);
        }
        match stop {
            Some(b':') => Ok(found),
            _ => Err(Error::Invalid(Reason::ContentLine)),
        }
    }
}

/// The escapes of RFC 6868, and whether one stands for a quote or a line feed.
fn decode(text: &str) -> (Cow<'_, str>, bool) {
    let mut out = String::with_capacity(text.len());
    let mut special = false;
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let decoded = match rest.peek() {
            Some('n') if c == '^' => Some('\n'),
            Some('\'') if c == '^' => Some('"'),
            Some('^') if c == '^' => Some('^'),
            _ => None,
        };
        special |= matches!(decoded, Some('\n' | '"'));
        if decoded.is_some() {
            rest.next();
        }
        out.push(decoded.unwrap_or(c));
    }
    (Cow::Owned(out), special)
}
