//! The call for a Temporal spec. It exists with the feature `temporal`.
use super::{Module, NamedPolicy, Object, Own, Problem, Text};
use occura_host::{open_temporal_spec, Handle, TemporalCalendar, TemporalSpec};

/// The lists of a calendar, in the order of the host.
const FIELDS: usize = 7;
/// The `u32` of a calendar: the number of ranges of each field, and the
/// address and length of its comment.
const CELL: usize = FIELDS + 2;

/// The arguments of [`Module::temporal_open`].
#[derive(Debug, Clone, Copy)]
pub struct TemporalArgs {
    /// Nine `u32` for each calendar, then for each exclusion.
    pub cells: usize,
    /// How many calendars there are.
    pub calendars: u32,
    /// How many exclusions there are.
    pub exclusions: u32,
    /// Three `i32` for each range of every field, in the order of the cells.
    pub ranges: usize,
    /// How many ranges there are.
    pub range_count: u32,
    /// An `u64` period and phase for each interval.
    pub intervals: usize,
    /// How many intervals there are.
    pub interval_count: u32,
    /// The address and length of each cron string, as two `u32`.
    pub crons: usize,
    /// How many cron strings there are.
    pub cron_count: u32,
    /// The start and the end, as two `i64`.
    pub bounds: usize,
    /// 1 if there is a start, plus 2 if there is an end.
    pub flags: u32,
    /// The zone, or (0, 0).
    pub zone: Text,
    /// The policy, or (0, 0).
    pub policy: Text,
    /// The length, or (0, 0).
    pub length: Text,
}

impl Module {
    /// Open a Temporal spec. The value is the handle of a schedule.
    pub fn temporal_open(&mut self, args: TemporalArgs, out: usize) -> u32 {
        self.simple(out, |m| {
            let handle = m.temporal(args)?;
            Ok(m.insert(Object::Schedule(Box::new(handle))))
        })
    }

    fn temporal(&self, args: TemporalArgs) -> Result<Handle, Problem> {
        let bad = Problem::Own(Own::BadBuffer);
        let times = |n: u32, each: usize| (n as usize).checked_mul(each).ok_or(bad);
        let count = (args.calendars as usize)
            .checked_add(args.exclusions as usize)
            .ok_or(bad)?;
        let cells = count.checked_mul(CELL).ok_or(bad)?;
        let cells = self.memory.load::<u32>(args.cells, cells)?;
        let ranges = times(args.range_count, 3)?;
        let ranges: Vec<[i32; 3]> = self
            .memory
            .load::<u32>(args.ranges, ranges)?
            .chunks_exact(3)
            .map(|r| [r[0] as i32, r[1] as i32, r[2] as i32])
            .collect();
        let intervals: Vec<[u64; 2]> = self
            .memory
            .load::<i64>(args.intervals, times(args.interval_count, 2)?)?
            .chunks_exact(2)
            .map(|i| [i[0] as u64, i[1] as u64])
            .collect();
        let crons = self
            .memory
            .load::<u32>(args.crons, times(args.cron_count, 2)?)?
            .chunks_exact(2)
            .map(|c| self.text((c[0] as usize, c[1] as usize)))
            .collect::<Result<Vec<_>, _>>()?;
        let bounds = self.memory.load::<i64>(args.bounds, 2)?;

        let mut rest = &ranges[..];
        let mut calendars = Vec::with_capacity(count);
        for cell in cells.chunks_exact(CELL) {
            let mut fields = [&rest[..0]; FIELDS];
            for (field, &n) in fields.iter_mut().zip(cell) {
                (*field, rest) = rest.split_at_checked(n as usize).ok_or(bad)?;
            }
            let [second, minute, hour, day_of_month, month, year, day_of_week] = fields;
            let comment = (cell[FIELDS] as usize, cell[FIELDS + 1] as usize);
            calendars.push(TemporalCalendar {
                second,
                minute,
                hour,
                day_of_month,
                month,
                year,
                day_of_week,
                comment: self.optional(comment)?.unwrap_or_default(),
            });
        }
        let (calendars, exclusions) = calendars.split_at(args.calendars as usize);
        let spec = TemporalSpec {
            calendars,
            intervals: &intervals,
            cron_strings: &crons,
            exclusions,
            start: (args.flags & 1 != 0).then(|| bounds[0]),
            end: (args.flags & 2 != 0).then(|| bounds[1]),
        };
        let zone = self.optional(args.zone)?;
        let policy = self.optional(args.policy)?;
        let length = self.optional(args.length)?;
        let policy = policy.map(NamedPolicy::from_name).transpose()?;
        Ok(open_temporal_spec(&spec, zone, policy, length)?)
    }
}
