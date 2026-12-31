package occura

import (
	"encoding/binary"
	"time"
)

// DefaultEffort is the limit on the work of one query unless another is given.
const DefaultEffort uint32 = 100_000

// The most items of a page, and one more than that.
const pageItems = 65_536

// Options are the arguments of Open that not every format needs. An empty
// string is an absent argument.
type Options struct {
	// Start is for rrule-value alone, such as 20250101T090000Z.
	Start string
	// Zone is an exact IANA name. Without one, the schedule is in UTC.
	Zone string
	// Policy resolves local times at offset changes.
	Policy string
	// Length is the value of a DURATION, such as P1DT2H, for every occurrence.
	Length string
}

// Schedule is an open schedule. Close it after use.
type Schedule struct {
	e      *Engine
	handle uint64
	effort uint32
}

// Open reads a schedule and checks that it can be evaluated.
func Open(format, text string, options Options) (*Schedule, error) {
	e, err := Default()
	if err != nil {
		return nil, err
	}
	return e.Open(format, text, options)
}

// Open reads a schedule and checks that it can be evaluated.
func (e *Engine) Open(format, text string, options Options) (s *Schedule, err error) {
	err = e.with(func(c *call) error {
		f, fl := c.text(format)
		t, tl := c.text(text)
		a, al := c.optional(options.Start)
		z, zl := c.optional(options.Zone)
		p, pl := c.optional(options.Policy)
		d, dl := c.optional(options.Length)
		r, err := c.run("occura_open", f, fl, t, tl, a, al, z, zl, p, pl, d, dl)
		if err == nil {
			s = &Schedule{e, uint64(r.value), DefaultEffort}
		}
		return err
	})
	return s, err
}

// WithEffort is the same schedule with another limit on the work of a query.
// Closing either closes both.
func (s *Schedule) WithEffort(effort uint32) *Schedule {
	return &Schedule{s.e, s.handle, effort}
}

// Close frees the schedule. Later calls are ClosedHandle. Closing twice is
// harmless.
func (s *Schedule) Close() {
	_ = s.e.with(func(c *call) error {
		c.invoke("occura_close", s.handle)
		return nil
	})
}

// instantOf runs a query for one instant.
func (s *Schedule) instantOf(name string, at time.Time) (found time.Time, err error) {
	t, err := seconds(at)
	if err != nil {
		return found, err
	}
	err = s.e.with(func(c *call) error {
		r, err := c.run(name, s.handle, uint64(t), uint64(s.effort))
		if err == nil {
			found = instant(r.value)
		}
		return err
	})
	return found, err
}

// Next is the least occurrence strictly after the instant. If there is none,
// the error is KnownEmpty or Exhausted.
func (s *Schedule) Next(after time.Time) (time.Time, error) {
	return s.instantOf("occura_next", after)
}

// Previous is the greatest occurrence strictly before the instant. The cron
// formats alone have it.
func (s *Schedule) Previous(before time.Time) (time.Time, error) {
	return s.instantOf("occura_previous", before)
}

// Matches says whether the instant is an occurrence.
func (s *Schedule) Matches(at time.Time) (matches bool, err error) {
	t, err := seconds(at)
	if err != nil {
		return false, err
	}
	err = s.e.with(func(c *call) error {
		r, err := c.run("occura_matches", s.handle, uint64(t), uint64(s.effort))
		matches = r.value != 0
		return err
	})
	return matches, err
}

// EndOf is the exclusive end of the occurrence that starts at the instant, and
// whether one does.
func (s *Schedule) EndOf(start time.Time) (end time.Time, found bool, err error) {
	t, err := seconds(start)
	if err != nil {
		return end, false, err
	}
	err = s.e.with(func(c *call) error {
		r, err := c.run("occura_end_of", s.handle, uint64(t), uint64(s.effort))
		if err == nil && r.count != 0 {
			end, found = instant(r.value), true
		}
		return err
	})
	return end, found, err
}

// Page is the first occurrences of a window.
type Page struct {
	Items []time.Time
	// More is the cursor for Resume, or nil if there are no others.
	More *time.Time
}

func (c *call) instants(address uint32, n int) []time.Time {
	b := c.read(address, n*8)
	out := make([]time.Time, n)
	for i := range out {
		out[i] = instant(int64(binary.LittleEndian.Uint64(b[i*8:])))
	}
	return out
}

func (s *Schedule) page(name string, max uint32, before ...time.Time) (page Page, err error) {
	args := []uint64{s.handle}
	for _, at := range before {
		t, err := seconds(at)
		if err != nil {
			return page, err
		}
		args = append(args, uint64(t))
	}
	err = s.e.with(func(c *call) error {
		room := int(min(max, pageItems))
		items := c.alloc(room * 8)
		r, err := c.run(name, append(args, uint64(max), uint64(s.effort), uint64(items), uint64(room))...)
		if err != nil {
			return err
		}
		page.Items = c.instants(items, int(r.count))
		if r.more {
			more := instant(r.value)
			page.More = &more
		}
		return nil
	})
	return page, err
}

// Between is the first occurrences in [start, end), at most max.
func (s *Schedule) Between(start, end time.Time, max uint32) (Page, error) {
	return s.page("occura_between", max, start, end)
}

// Resume is the page after the cursor of a page of the same window.
func (s *Schedule) Resume(start, end, last time.Time, max uint32) (Page, error) {
	return s.page("occura_resume", max, start, end, last)
}

// Span is an occurrence with its start and end.
type Span struct {
	// Key names the occurrence in its schedule. It equals the start, except in a
	// calendar, where it is the start before a change moved it.
	Key, Start, End time.Time
}

// Cursor is where to continue a page of spans.
type Cursor struct{ Start, Key time.Time }

// SpanPage is the first occurrences that overlap a window, by their starts.
type SpanPage struct {
	Items []Span
	// More is the cursor for ResumeOverlapping, or nil if there are no others.
	More *Cursor
}

func (s *Schedule) spans(name string, max uint32, before ...time.Time) (page SpanPage, err error) {
	args := []uint64{s.handle}
	for _, at := range before {
		t, err := seconds(at)
		if err != nil {
			return page, err
		}
		args = append(args, uint64(t))
	}
	err = s.e.with(func(c *call) error {
		room := int(min(max, pageItems))
		keys, starts, ends := c.alloc(room*8), c.alloc(room*8), c.alloc(room*8)
		cursor := c.alloc(16)
		r, err := c.run(name, append(args, uint64(max), uint64(s.effort),
			uint64(keys), uint64(starts), uint64(ends), uint64(cursor), uint64(room))...)
		if err != nil {
			return err
		}
		n := int(r.count)
		k, a, b := c.instants(keys, n), c.instants(starts, n), c.instants(ends, n)
		page.Items = make([]Span, n)
		for i := range page.Items {
			page.Items[i] = Span{k[i], a[i], b[i]}
		}
		if r.more {
			more := c.instants(cursor, 2)
			page.More = &Cursor{more[0], more[1]}
		}
		return nil
	})
	return page, err
}

// Overlapping is the first occurrences that overlap [start, end), at most max:
// those that start in it and those in progress at start.
func (s *Schedule) Overlapping(start, end time.Time, max uint32) (SpanPage, error) {
	return s.spans("occura_overlapping", max, start, end)
}

// ResumeOverlapping is the page after the cursor of a page of the same window.
func (s *Schedule) ResumeOverlapping(start, end time.Time, more Cursor, max uint32) (SpanPage, error) {
	return s.spans("occura_resume_overlapping", max, start, end, more.Start, more.Key)
}

// Unmatched is the keys of the changed instances that no rule contains. Only a
// row of a calendar file has any.
func (s *Schedule) Unmatched() (keys []time.Time, err error) {
	err = s.e.with(func(c *call) error {
		room := 64
		for {
			items := c.alloc(room * 8)
			r, err := c.run("occura_unmatched", s.handle, uint64(s.effort), uint64(items), uint64(room))
			if err != nil && int(r.count) > room {
				room = int(r.count)
				continue
			}
			if err == nil {
				keys = c.instants(items, int(r.count))
			}
			return err
		}
	})
	return keys, err
}
