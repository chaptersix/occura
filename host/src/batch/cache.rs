//! Zones kept between calls.
use super::call::{chunked, Source};
use super::{Batch, Rows};
use alloc::{collections::BTreeMap, string::String};
use core::{cell::RefCell, ops::Range};
use occura::recurrence::{Error, IanaZone};

/// Loaded zones, for a caller to keep between calls of [`Rows::with_cache`].
///
/// It never changes a result. Only bundled IANA names enter, so its size is
/// bounded however many calls use it.
#[derive(Debug, Default)]
pub struct ZoneCache {
    pub(super) zones: BTreeMap<String, IanaZone>,
}

impl ZoneCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// The zone of an exact name, loading it the first time.
    pub(super) fn load(&mut self, name: &str) -> Result<IanaZone, Error> {
        if let Some(zone) = self.zones.get(name) {
            return Ok(zone.clone());
        }
        let loaded = IanaZone::load(name)?;
        self.zones.insert(name.into(), loaded.clone());
        Ok(loaded)
    }
}

/// [`Rows`] that take their zones from a [`ZoneCache`], from
/// [`Rows::with_cache`]. Each call is that of `Rows`, with the same results,
/// status codes, effort and [cancellation](Rows::until).
#[derive(Debug)]
pub struct CachedRows<'a> {
    rows: Rows<'a>,
    /// Borrowed once for the length of a call, which never starts another.
    zones: RefCell<&'a mut ZoneCache>,
}

impl<'a> Rows<'a> {
    /// The same rows, whose calls load only the zones that `cache` does not
    /// have yet and leave them there.
    pub fn with_cache(&self, cache: &'a mut ZoneCache) -> CachedRows<'a> {
        CachedRows {
            rows: *self,
            zones: RefCell::new(cache),
        }
    }
}

impl Source for CachedRows<'_> {
    fn rows(&self) -> usize {
        self.rows.len()
    }
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool) {
        chunked(&self.rows, range, &mut self.zones.borrow_mut(), each);
    }
    fn cancelled(&self) -> bool {
        self.rows.cancelled()
    }
}

impl CachedRows<'_> {
    /// [`Rows::open`].
    pub fn open(&self) -> Batch {
        let mut zones = self.zones.borrow_mut();
        Batch::build(&self.rows, 0..self.rows.len(), &mut zones, true)
    }
}
