package occura

import (
	"context"
	"encoding/binary"
	"math"
	"time"
)

// Row is one schedule of a batch: the arguments of Open.
type Row struct {
	Format, Text string
	Options
}

// Batch is many schedules that are asked together. Close it after use.
//
// A batch call takes a context. It asks the module for a few rows at a time and
// looks at the context between them. Once the context is done, the call returns
// its error with the results so far, and Resume names the first row that was
// not attempted.
type Batch struct {
	e      *Engine
	handle uint64
	rows   int
}

// cancelRows is the most rows that the module answers between two looks at the
// context.
const cancelRows = 256

// The most pairs or entries that a call makes room for on its own.
const batchRoom = 1 << 20

// NoRow is the row of a group without a result.
const NoRow = -1

// OpenBatch opens every row and keeps the compiled schedules. A row that does
// not open keeps its status.
func (e *Engine) OpenBatch(rows []Row) (*Batch, error) { return e.openBatch(rows, true) }

// OpenStream keeps the text of the rows and not the plans, and each call opens
// the rows that it needs again. That takes more time, and less memory if most
// rows differ.
func (e *Engine) OpenStream(rows []Row) (*Batch, error) { return e.openBatch(rows, false) }

func (e *Engine) openBatch(rows []Row, keep bool) (b *Batch, err error) {
	err = e.with(func(c *call) error {
		// Write each distinct string once.
		written := map[string][2]uint64{}
		cells := make([]byte, 0, len(rows)*48)
		for _, row := range rows {
			for i, s := range []string{row.Format, row.Text, row.Start, row.Zone, row.Policy, row.Length} {
				var cell [2]uint64
				// The format and the text are never absent.
				if i < 2 || s != "" {
					var ok bool
					if cell, ok = written[s]; !ok {
						cell[0], cell[1] = c.text(s)
						written[s] = cell
					}
				}
				cells = binary.LittleEndian.AppendUint32(cells, uint32(cell[0]))
				cells = binary.LittleEndian.AppendUint32(cells, uint32(cell[1]))
			}
		}
		address := c.alloc(len(cells))
		c.write(address, cells)
		kept := uint64(0)
		if keep {
			kept = 1
		}
		r, err := c.run("occura_batch_open", uint64(address), uint64(len(rows)), kept)
		if err == nil {
			b = &Batch{e, uint64(r.value), len(rows)}
		}
		return err
	})
	return b, err
}

// Len is the number of rows.
func (b *Batch) Len() int { return b.rows }

// Close frees the batch.
func (b *Batch) Close() {
	_ = b.e.with(func(c *call) error {
		c.invoke("occura_close", b.handle)
		return nil
	})
}

// Row is the schedule of one row, to close on its own.
func (b *Batch) Row(row int) (s *Schedule, err error) {
	if row < 0 || row >= b.rows {
		return nil, shape()
	}
	err = b.e.with(func(c *call) error {
		r, err := c.run("occura_batch_row", b.handle, uint64(row))
		if err == nil {
			s = &Schedule{b.e, uint64(r.value), DefaultEffort}
		}
		return err
	})
	return s, err
}

func shape() error {
	return &Error{Status: Invalid, Reason: reasonBatchShape, message: "invalid: batch columns of different shapes"}
}

type batchOptions struct {
	from, to   int
	effort     uint32
	callEffort uint64
	after      []time.Time
	room       int
}

// BatchOption changes a batch call.
type BatchOption func(*batchOptions)

// Rows asks the rows from up to but not including to, and all by default. The
// results have one entry for each.
func Rows(from, to int) BatchOption { return func(o *batchOptions) { o.from, o.to = from, to } }

// Effort limits the work of each row. It is DefaultEffort by default.
func Effort(effort uint32) BatchOption { return func(o *batchOptions) { o.effort = effort } }

// CallEffort limits the call, of which every attempted row takes its effort.
func CallEffort(effort uint64) BatchOption { return func(o *batchOptions) { o.callEffort = effort } }

// AfterEach gives Next, Earliest and Least a cursor for each row of the call, in
// place of their one instant.
func AfterEach(after []time.Time) BatchOption { return func(o *batchOptions) { o.after = after } }

// Room is the most pairs or entries of Due and Spans, at least the maximum of a
// row. If those of a row do not fit, Resume is that row.
func Room(room int) BatchOption { return func(o *batchOptions) { o.room = room } }

func (b *Batch) options(options []BatchOption) (batchOptions, error) {
	o := batchOptions{to: b.rows, effort: DefaultEffort, callEffort: math.MaxUint64, room: -1}
	for _, option := range options {
		option(&o)
	}
	if o.from < 0 || o.to < o.from || o.to > b.rows || (o.after != nil && len(o.after) != o.to-o.from) {
		return o, shape()
	}
	return o, nil
}

// chunks calls f for consecutive parts of the rows of a call until one stops.
// f gets the part, what is left of the effort of the call and returns the row
// to continue from, or -1. A call without rows still asks once.
func (o batchOptions) chunks(
	ctx context.Context, f func(from, to int, callEffort uint64) (int, error),
) (int, error) {
	left := o.callEffort
	for from := o.from; ; {
		if err := ctx.Err(); err != nil && from < o.to {
			return from, err
		}
		to := min(o.to, from+cancelRows)
		resume, err := f(from, to, left)
		if err != nil || resume >= 0 || to >= o.to {
			return resume, err
		}
		if left != math.MaxUint64 {
			// The module attempted all of them, so each took its effort.
			left -= uint64(to-from) * uint64(o.effort)
		}
		from = to
	}
}

// Answers has an entry for each row of the call.
type Answers struct {
	Status []Status
	Reason []uint32
	// Time is the zero time unless the status is ok.
	Time []time.Time
	// Resume is the row to continue from, or -1.
	Resume int
}

// OK says whether row i of the call has a result.
func (a Answers) OK(i int) bool { return a.Status[i] == statusOK }

func newAnswers(n int) Answers {
	a := Answers{make([]Status, n), make([]uint32, n), make([]time.Time, n), -1}
	for i := range a.Status {
		a.Status[i] = NotAttempted
	}
	return a
}

func (c *call) u32s(address uint32, n int) []uint32 {
	data := c.read(address, n*4)
	out := make([]uint32, n)
	for i := range out {
		out[i] = binary.LittleEndian.Uint32(data[i*4:])
	}
	return out
}

func (c *call) putU32s(values []uint32) uint32 {
	data := make([]byte, 0, len(values)*4)
	for _, v := range values {
		data = binary.LittleEndian.AppendUint32(data, v)
	}
	address := c.alloc(len(data))
	c.write(address, data)
	return address
}

func (c *call) putInstants(values []time.Time, room int) (uint32, error) {
	data := make([]byte, room*8)
	for i, v := range values {
		t, err := seconds(v)
		if err != nil {
			return 0, err
		}
		binary.LittleEndian.PutUint64(data[i*8:], uint64(t))
	}
	address := c.alloc(len(data))
	c.write(address, data)
	return address, nil
}

// next runs a call that answers Next for each row. args gives the arguments
// after the columns, and then reads what else the call wrote.
func (b *Batch) next(
	ctx context.Context, name string, after time.Time, o batchOptions,
	args func(c *call, from, to int) ([]uint64, func(), error),
) (Answers, error) {
	out := newAnswers(o.to - o.from)
	resume, err := o.chunks(ctx, func(from, to int, left uint64) (resume int, err error) {
		resume = -1
		err = b.e.with(func(c *call) error {
			n := to - from
			var all int64
			var each uint32
			if o.after != nil {
				var err error
				if each, err = c.putInstants(o.after[from-o.from:to-o.from], n); err != nil {
					return err
				}
			} else {
				var err error
				if all, err = seconds(after); err != nil {
					return err
				}
			}
			status, reason, unix := c.alloc(n*4), c.alloc(n*4), c.alloc(n*8)
			more, read, err := args(c, from, to)
			if err != nil {
				return err
			}
			r, err := c.run(name, append([]uint64{b.handle, uint64(from), uint64(to), uint64(all), uint64(each),
				uint64(o.effort), left, uint64(status), uint64(reason), uint64(unix)}, more...)...)
			if err != nil {
				return err
			}
			// The call of least has no length to report, only where to continue.
			if r.more {
				resume = int(r.value)
			}
			times := c.instants(unix, n)
			reasons := c.u32s(reason, n)
			for i, s := range c.u32s(status, n) {
				at := from - o.from + i
				out.Status[at], out.Reason[at] = Status(s), reasons[i]
				if Status(s) == statusOK {
					out.Time[at] = times[i]
				}
			}
			if read != nil {
				read()
			}
			return nil
		})
		return resume, err
	})
	out.Resume = resume
	return out, err
}

// Next is the least occurrence of each row strictly after the instant.
func (b *Batch) Next(ctx context.Context, after time.Time, options ...BatchOption) (Answers, error) {
	o, err := b.options(options)
	if err != nil {
		return Answers{Resume: -1}, err
	}
	return b.next(ctx, "occura_batch_next", after, o,
		func(*call, int, int) ([]uint64, func(), error) { return nil, nil, nil })
}

// Best is rows and their occurrences. Pass it on to the call for other rows to
// combine them.
type Best struct {
	// Row is NoRow for a group without a result, and then Time is zero.
	Row  []int
	Time []time.Time
}

func (c *call) putBest(best Best, room int) (row, unix uint32, err error) {
	rows := make([]uint32, room)
	for i := range rows {
		rows[i] = math.MaxUint32
	}
	times := make([]time.Time, len(best.Row))
	for i, r := range best.Row {
		times[i] = time.Unix(0, 0)
		if r != NoRow {
			rows[i], times[i] = uint32(r), best.Time[i]
		}
	}
	row = c.putU32s(rows)
	unix, err = c.putInstants(times, room)
	return row, unix, err
}

func (c *call) best(row, unix uint32, n int) Best {
	best := Best{make([]int, n), c.instants(unix, n)}
	for i, r := range c.u32s(row, n) {
		best.Row[i] = int(r)
		if r == math.MaxUint32 {
			best.Row[i], best.Time[i] = NoRow, time.Time{}
		}
	}
	return best
}

// Earliest is Next, and the most least results by instant and then row. best is
// the zero value for the first call.
func (b *Batch) Earliest(
	ctx context.Context, after time.Time, most int, best Best, options ...BatchOption,
) (Answers, Best, error) {
	o, err := b.options(options)
	if err != nil || most < 0 || len(best.Row) > most || len(best.Row) != len(best.Time) {
		return Answers{Resume: -1}, best, shape()
	}
	answers, err := b.next(ctx, "occura_batch_earliest", after, o,
		func(c *call, _, to int) ([]uint64, func(), error) {
			// No more entries than these can be in use after the call.
			room := min(most, len(best.Row)+to-o.from)
			row, unix, err := c.putBest(best, room)
			read := func() { best = c.best(row, unix, int(c.record().count)) }
			return []uint64{uint64(row), uint64(unix), uint64(room), uint64(len(best.Row))}, read, err
		})
	return answers, best, err
}

// Least is Next, and the least result of each group. group has a number below
// groups for each row of the call. best is the zero value for the first call.
func (b *Batch) Least(
	ctx context.Context, after time.Time, group []uint32, groups int, best Best, options ...BatchOption,
) (Answers, Best, error) {
	o, err := b.options(options)
	if err != nil || len(group) != o.to-o.from || groups < 0 ||
		(best.Row != nil && (len(best.Row) != groups || len(best.Time) != groups)) {
		return Answers{Resume: -1}, best, shape()
	}
	answers, err := b.next(ctx, "occura_batch_least", after, o,
		func(c *call, from, to int) ([]uint64, func(), error) {
			of := c.putU32s(group[from-o.from : to-o.from])
			row, unix, err := c.putBest(best, groups)
			read := func() { best = c.best(row, unix, groups) }
			return []uint64{uint64(of), uint64(row), uint64(unix), uint64(groups)}, read, err
		})
	return answers, best, err
}

// Pair is an occurrence of a row.
type Pair struct {
	Row  int
	Time time.Time
}

// Entry is an occurrence of a row with its start and end.
type Entry struct {
	Row int
	Span
}

// Window is what Due and Spans say about each row of the call.
type Window struct {
	Status []Status
	Reason []uint32
	// More says that the window holds more than the items of the row.
	More []bool
	// Resume is the row to continue from, or -1.
	Resume int
}

// Due is the pairs of Between for each row, by row and then instant.
type Due struct {
	Window
	Pairs []Pair
}

// Spans is the entries of Overlapping for each row, by row and then start.
type Spans struct {
	Window
	Entries []Entry
}

// pages runs due, or spans with three columns of instants in place of one.
func (b *Batch) pages(
	ctx context.Context, name string, columns int, start, end time.Time, max uint32, options []BatchOption,
) (w Window, rows []int, values [3][]time.Time, err error) {
	w.Resume = -1
	o, err := b.options(options)
	if err != nil {
		return w, nil, values, err
	}
	from, err := seconds(start)
	if err != nil {
		return w, nil, values, err
	}
	to, err := seconds(end)
	if err != nil {
		return w, nil, values, err
	}
	n := o.to - o.from
	w.Status, w.Reason, w.More = make([]Status, n), make([]uint32, n), make([]bool, n)
	for i := range w.Status {
		w.Status[i] = NotAttempted
	}
	// The module refuses a larger maximum, and needs no room for it.
	most := int(min(max, pageItems+1))
	room := o.room
	if room < 0 {
		room = batchRoom
		if most == 0 || n < batchRoom/most {
			room = n * most
		}
		if room < most {
			room = most
		}
	}
	w.Resume, err = o.chunks(ctx, func(first, past int, left uint64) (resume int, err error) {
		resume = -1
		err = b.e.with(func(c *call) error {
			// The module needs room for one full row. Whether the next one
			// fits into less is known only after it, so ask those one by one.
			one := len(rows) > 0 && room-len(rows) < most
			for row := first; row < past; {
				free := room - len(rows)
				here, k := free, past-row
				if one {
					here, k = most, 1
				}
				status, reason, more := c.alloc(k*4), c.alloc(k*4), c.alloc(k)
				rowColumn := c.alloc(here * 4)
				args := []uint64{b.handle, uint64(row), uint64(row + k), uint64(from), uint64(to), uint64(max),
					uint64(o.effort), left, uint64(status), uint64(reason), uint64(more), uint64(rowColumn)}
				var out [3]uint32
				for i := range columns {
					out[i] = c.alloc(here * 8)
					args = append(args, uint64(out[i]))
				}
				r, err := c.run(name, append(args, uint64(here))...)
				if err != nil {
					return err
				}
				used := int(r.count)
				if one && used > free {
					resume = row
					return nil
				}
				reasons := c.u32s(reason, k)
				flags := c.read(more, k)
				for i, s := range c.u32s(status, k) {
					at := row - o.from + i
					w.Status[at], w.Reason[at], w.More[at] = Status(s), reasons[i], flags[i] != 0
				}
				for _, v := range c.u32s(rowColumn, used) {
					rows = append(rows, int(v))
				}
				for i := range columns {
					values[i] = append(values[i], c.instants(out[i], used)...)
				}
				if r.more {
					resume = int(r.value)
					return nil
				}
				row += k
				if left != math.MaxUint64 {
					left -= uint64(k) * uint64(o.effort)
				}
			}
			return nil
		})
		return resume, err
	})
	return w, rows, values, err
}

// Due is Between of each row with at most max items.
func (b *Batch) Due(
	ctx context.Context, start, end time.Time, max uint32, options ...BatchOption,
) (Due, error) {
	w, rows, values, err := b.pages(ctx, "occura_batch_due", 1, start, end, max, options)
	due := Due{Window: w, Pairs: make([]Pair, len(rows))}
	for i, row := range rows {
		due.Pairs[i] = Pair{row, values[0][i]}
	}
	return due, err
}

// Spans is Overlapping of each row with at most max occurrences.
func (b *Batch) Spans(
	ctx context.Context, start, end time.Time, max uint32, options ...BatchOption,
) (Spans, error) {
	w, rows, values, err := b.pages(ctx, "occura_batch_spans", 3, start, end, max, options)
	spans := Spans{Window: w, Entries: make([]Entry, len(rows))}
	for i, row := range rows {
		spans.Entries[i] = Entry{row, Span{values[0][i], values[1][i], values[2][i]}}
	}
	return spans, err
}
