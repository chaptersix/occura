package occura

import (
	"encoding/binary"
	"time"
)

// Range is a range of a Temporal calendar field, with the raw numbers of the
// protobuf message: an End of zero below Start means Start, and a Step of zero
// means one.
type Range struct{ Start, End, Step int32 }

// TemporalCalendar is a structured calendar. No default is filled in: an empty
// Year is every year, and any other empty field selects nothing.
type TemporalCalendar struct {
	Second, Minute, Hour, DayOfMonth, Month, Year, DayOfWeek []Range
	Comment                                                  string
}

// Interval selects the instants Phase seconds after each multiple of Every
// seconds since 1970.
type Interval struct{ Every, Phase uint64 }

// TemporalSpec is the time selection of a Temporal ScheduleSpec: the union of
// the calendars, intervals and cron strings, within the bounds, without the
// exclusions. Jitter is not represented.
type TemporalSpec struct {
	Calendars   []TemporalCalendar
	Intervals   []Interval
	CronStrings []string
	Exclusions  []TemporalCalendar
	// Start and End are inclusive. The zero time is no bound.
	Start, End time.Time
}

// OpenTemporalSpec opens a spec. Options.Start has no meaning here and no
// policy is literal-clock.
func OpenTemporalSpec(spec TemporalSpec, options Options) (*Schedule, error) {
	e, err := Default()
	if err != nil {
		return nil, err
	}
	return e.OpenTemporalSpec(spec, options)
}

// OpenTemporalSpec opens a spec. Options.Start has no meaning here and no
// policy is literal-clock.
func (e *Engine) OpenTemporalSpec(spec TemporalSpec, options Options) (s *Schedule, err error) {
	if options.Start != "" {
		// As UnexpectedStart of Open.
		return nil, &Error{Status: Invalid, Reason: 4, message: "invalid: unexpected start"}
	}
	var bounds [2]int64
	var flags uint64
	for i, at := range []time.Time{spec.Start, spec.End} {
		if at.IsZero() {
			continue
		}
		if bounds[i], err = seconds(at); err != nil {
			return nil, err
		}
		flags |= 1 << i
	}
	le := binary.LittleEndian
	err = e.with(func(c *call) error {
		var cells, ranges, intervals, crons, ends []byte
		count := 0
		for _, calendar := range append(append([]TemporalCalendar(nil), spec.Calendars...), spec.Exclusions...) {
			for _, field := range [][]Range{
				calendar.Second, calendar.Minute, calendar.Hour, calendar.DayOfMonth,
				calendar.Month, calendar.Year, calendar.DayOfWeek,
			} {
				cells = le.AppendUint32(cells, uint32(len(field)))
				for _, r := range field {
					ranges = le.AppendUint32(ranges, uint32(r.Start))
					ranges = le.AppendUint32(ranges, uint32(r.End))
					ranges = le.AppendUint32(ranges, uint32(r.Step))
				}
				count += len(field)
			}
			address, length := c.optional(calendar.Comment)
			cells = le.AppendUint32(cells, uint32(address))
			cells = le.AppendUint32(cells, uint32(length))
		}
		for _, i := range spec.Intervals {
			intervals = le.AppendUint64(le.AppendUint64(intervals, i.Every), i.Phase)
		}
		for _, text := range spec.CronStrings {
			address, length := c.text(text)
			crons = le.AppendUint32(le.AppendUint32(crons, uint32(address)), uint32(length))
		}
		ends = le.AppendUint64(le.AppendUint64(ends, uint64(bounds[0])), uint64(bounds[1]))
		column := func(data []byte) uint64 {
			address := c.alloc(len(data))
			c.write(address, data)
			return uint64(address)
		}
		z, zl := c.optional(options.Zone)
		p, pl := c.optional(options.Policy)
		d, dl := c.optional(options.Length)
		r, err := c.run("occura_temporal_open",
			column(cells), uint64(len(spec.Calendars)), uint64(len(spec.Exclusions)),
			column(ranges), uint64(count),
			column(intervals), uint64(len(spec.Intervals)),
			column(crons), uint64(len(spec.CronStrings)),
			column(ends), flags, z, zl, p, pl, d, dl)
		if err == nil {
			s = &Schedule{e, uint64(r.value), DefaultEffort}
		}
		return err
	})
	return s, err
}
