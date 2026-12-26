//! One row to a [`Series`]: the master to a plan, and its overrides.
use super::{Error, Event, Fault, Policy, Reason, Series, Zone, Zones};

/// The most overrides of one row.
#[allow(dead_code)]
const OVERRIDES: usize = 65_536;

/// The series of a row, or its first fault.
pub(super) fn compile(
    _: &Event<'_>,
    _: &dyn Zones,
    _: Option<&Zone>,
    _: Policy,
) -> (Result<Series, Fault>, usize) {
    let fault = Fault::new(Error::Unsupported(Reason::Property), 0);
    (Err(fault), usize::MAX)
}
