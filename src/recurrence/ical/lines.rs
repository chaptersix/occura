use super::{Fault, Line, Lines};
#[derive(Debug, Clone)]
pub(super) struct Lexer<'a>(#[allow(dead_code)] &'a [u8]);
impl<'a> Lexer<'a> {
    pub(super) fn new(rest: &'a [u8], _: usize) -> Self {
        Self(rest)
    }
}
impl Iterator for Lines<'_> {
    type Item = Result<Line, Fault>;
    fn next(&mut self) -> Option<Self::Item> {
        None
    }
}
