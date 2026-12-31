package occura

import (
	"strings"
)

// CalendarOptions are those of OpenCalendar. An empty string is the default.
type CalendarOptions struct {
	// Zone is that of times without a TZID and of dates.
	Zone string
	// Policy is for every row.
	Policy string
	// Zones says where the zone of a TZID comes from: bundled, unknown or file.
	Zones string
}

// Calendar is the events, to-dos and journal entries of a calendar file, one
// for each row, with every call of a Batch.
type Calendar struct{ Batch }

// OpenCalendar reads a calendar file. A fault inside an event is the status of
// its row. Any other is the error, with its line.
func OpenCalendar(text []byte, options CalendarOptions) (*Calendar, error) {
	e, err := Default()
	if err != nil {
		return nil, err
	}
	return e.OpenCalendar(text, options)
}

// OpenCalendar reads a calendar file. A fault inside an event is the status of
// its row. Any other is the error, with its line.
func (e *Engine) OpenCalendar(text []byte, options CalendarOptions) (calendar *Calendar, err error) {
	err = e.with(func(c *call) error {
		address := c.alloc(len(text))
		c.write(address, text)
		z, zl := c.optional(options.Zone)
		p, pl := c.optional(options.Policy)
		s, sl := c.optional(options.Zones)
		r, err := c.run("occura_calendar_open", uint64(address), uint64(len(text)), z, zl, p, pl, s, sl)
		if err != nil {
			if fault, ok := err.(*Error); ok {
				fault.Line = int(r.value)
			}
			return err
		}
		calendar = &Calendar{Batch{e, uint64(r.value), int(r.count)}}
		return nil
	})
	return calendar, err
}

// text is a text of a row and whether the row has it.
func (cal *Calendar) text(name string, row int) (text string, found bool, err error) {
	if row < 0 || row >= cal.rows {
		return "", false, shape()
	}
	err = cal.e.with(func(c *call) error {
		value, r := c.string(name, cal.handle, uint64(row))
		text, found = value, r.value != 0
		return nil
	})
	return text, found, err
}

// Kind is VEVENT, VTODO or VJOURNAL.
func (cal *Calendar) Kind(row int) (string, error) {
	text, _, err := cal.text("occura_calendar_kind", row)
	return text, err
}

// UID is the decoded UID, and false for a row without one that can be read.
func (cal *Calendar) UID(row int) (string, bool, error) {
	return cal.text("occura_calendar_uid", row)
}

// Method is the METHOD of the calendar object of the row, and false without
// one. A row with one is a message about an event.
func (cal *Calendar) Method(row int) (string, bool, error) {
	return cal.text("occura_calendar_method", row)
}

func (cal *Calendar) line(name string, row int) (line int, err error) {
	if row < 0 || row >= cal.rows {
		return 0, shape()
	}
	err = cal.e.with(func(c *call) error {
		r, err := c.run(name, cal.handle, uint64(row))
		if r.count != 0 {
			line = int(r.value)
		}
		return err
	})
	return line, err
}

// Line is that where the row begins, from 1.
func (cal *Calendar) Line(row int) (int, error) { return cal.line("occura_calendar_line", row) }

// FaultLine is the line that the fault of the row names, or 0 without one.
func (cal *Calendar) FaultLine(row int) (int, error) {
	return cal.line("occura_calendar_fault_line", row)
}

// ZoneVersion is a time zone that a row used.
type ZoneVersion struct{ Name, Version string }

// ZoneVersions is every time zone that a row used, or nil for a row that did
// not open.
func (cal *Calendar) ZoneVersions(row int) ([]ZoneVersion, error) {
	text, _, err := cal.text("occura_calendar_zone_versions", row)
	if err != nil {
		return nil, err
	}
	lines := strings.Split(text, "\n")
	var versions []ZoneVersion
	for i := 0; i+1 < len(lines); i += 2 {
		versions = append(versions, ZoneVersion{lines[i], lines[i+1]})
	}
	return versions, nil
}
