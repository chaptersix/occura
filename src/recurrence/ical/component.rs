use super::{Fault, Stream};
pub(super) fn read(_: &[u8]) -> (Result<Stream<'_>, Fault>, usize) {
    let (methods, rows) = Default::default();
    (Ok(Stream { methods, rows }), usize::MAX)
}
