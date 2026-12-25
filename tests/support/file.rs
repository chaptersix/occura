//! A calendar file as the examples of docs/icalendar.md write one: numbered lines
//! with changes. Not every target uses each change.
#![allow(dead_code)]

/// The lines of a file, each with those inserted after it. Changes name the
/// lines of the unchanged file.
#[derive(Clone)]
pub struct File(Vec<Vec<Vec<u8>>>);

impl File {
    pub fn new<'a>(lines: impl IntoIterator<Item = &'a &'a str>) -> Self {
        let lines = lines.into_iter();
        Self(lines.map(|line| vec![line.as_bytes().to_vec()]).collect())
    }
    /// `n` = `line`
    pub fn set(mut self, n: usize, line: impl AsRef<[u8]>) -> Self {
        self.0[n - 1][0] = line.as_ref().to_vec();
        self
    }
    /// `n` + `lines`
    pub fn after<T: AsRef<[u8]>>(mut self, n: usize, lines: impl IntoIterator<Item = T>) -> Self {
        let lines = lines.into_iter().map(|line| line.as_ref().to_vec());
        self.0[n - 1].extend(lines);
        self
    }
    /// `n` −
    pub fn cut(mut self, lines: impl IntoIterator<Item = usize>) -> Self {
        for n in lines {
            self.0[n - 1].remove(0);
        }
        self
    }
    pub fn ending(&self, end: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for line in self.0.iter().flatten() {
            out.extend_from_slice(line);
            out.extend_from_slice(end);
        }
        out
    }
    pub fn octets(&self) -> Vec<u8> {
        self.ending(b"\r\n")
    }
}
