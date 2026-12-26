//! The calls for calendar files. They exist with the feature `calendar`.
use super::{Batch, Module, NamedPolicy, Object, Own, Problem, Record, Rows, Text, SHAPE};
use occura_host::{open_calendar, Calendar, CalendarStop, ZoneSource};
use std::{collections::BTreeMap, ops::Deref, rc::Rc};

/// What the handle of a batch keeps: the rows of the caller or of a file.
#[derive(Debug)]
pub enum Held {
    Batch(Batch),
    Calendar(Calendar),
}

/// Every call of a batch takes both.
impl Deref for Held {
    type Target = Batch;
    fn deref(&self) -> &Batch {
        match self {
            Self::Batch(batch) => batch,
            Self::Calendar(calendar) => calendar.batch(),
        }
    }
}

pub fn opened(rows: &Rows<'_>) -> Held {
    Held::Batch(rows.open())
}

impl Module {
    /// Open the rows of a calendar file. The value is the handle of a batch and
    /// the count is the number of its rows. The octets need not be UTF-8.
    ///
    /// If the call fails, the value is the line of the fault, or 0 if the fault
    /// is not in the file.
    pub fn calendar_open(
        &mut self,
        octets: Text,
        zone: Text,
        policy: Text,
        zones: Text,
        out: usize,
    ) -> u32 {
        self.call(out, |m| {
            let plain = |problem| (problem, Record::default());
            let calendar = m.calendar(octets, zone, policy, zones).map_err(plain)?;
            let calendar = calendar.map_err(|CalendarStop { stop, line, .. }| {
                (stop.into(), Record::value(line.unwrap_or(0) as i64))
            })?;
            let count = calendar.batch().len() as u32;
            let handle = m.insert(Object::Batch(Rc::new(Held::Calendar(calendar))));
            Ok(Record { count, ..handle })
        })
    }

    fn calendar(
        &self,
        (address, len): Text,
        zone: Text,
        policy: Text,
        zones: Text,
    ) -> Result<Result<Calendar, CalendarStop>, Problem> {
        if address == 0 {
            return Err(Problem::Own(Own::BadBuffer));
        }
        let octets = self.memory.read(address, len)?;
        let zone = self.optional(zone)?;
        let policy = self.optional(policy)?;
        let zones = self.optional(zones)?;
        let policy = policy.map(NamedPolicy::from_name).transpose()?;
        let zones = zones.map(ZoneSource::from_name).transpose()?;
        Ok(open_calendar(octets, zone, policy, zones))
    }

    /// A line of a row. The count is 0 if it has none, and else 1 with the line
    /// as the value.
    pub fn calendar_line(
        &mut self,
        handle: u64,
        row: u32,
        line: impl FnOnce(&Calendar, usize) -> Option<usize>,
        out: usize,
    ) -> u32 {
        self.simple(out, |m| {
            let row = row as usize;
            let line = line(calendar_of(&m.objects, handle, row)?, row);
            Ok(Record {
                value: line.unwrap_or(0) as i64,
                count: line.is_some().into(),
                ..Record::default()
            })
        })
    }

    /// A text of a row. The count is its length even if there is no room for
    /// it. The value is 0 if the row has none, and else 1.
    pub fn calendar_text(
        &mut self,
        handle: u64,
        row: u32,
        part: impl FnOnce(&Calendar, usize) -> Option<&str>,
        text: usize,
        room: u32,
        out: usize,
    ) -> u32 {
        self.call(out, |m| {
            let plain = |problem| (problem, Record::default());
            m.memory.check::<u8>(text, room as usize).map_err(plain)?;
            let row = row as usize;
            let calendar = calendar_of(&m.objects, handle, row).map_err(plain)?;
            let Some(part) = part(calendar, row) else {
                return Ok(Record::default());
            };
            let record = Record {
                value: 1,
                count: part.len() as u32,
                ..Record::default()
            };
            if record.count > room {
                return Err((Problem::Own(Own::BufferTooSmall), record));
            }
            m.memory.store(text, part.as_bytes()).map_err(plain)?;
            Ok(record)
        })
    }
}

/// The calendar of a handle, if it has the row.
fn calendar_of(
    objects: &BTreeMap<u64, Object>,
    handle: u64,
    row: usize,
) -> Result<&Calendar, Problem> {
    let closed = Problem::Own(Own::ClosedHandle);
    let Some(Object::Batch(held)) = objects.get(&handle) else {
        return Err(closed);
    };
    let Held::Calendar(calendar) = &**held else {
        return Err(closed);
    };
    if row >= calendar.batch().len() {
        return Err(SHAPE);
    }
    Ok(calendar)
}
