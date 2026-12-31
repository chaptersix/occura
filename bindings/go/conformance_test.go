package occura_test

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"reflect"
	"slices"
	"testing"
	"time"

	occura "github.com/chaptersix/occura/bindings/go"
)

type open struct {
	Format, Text                string
	Start, Zone, Policy, Length *string
}

type calendarOpen struct {
	Text, Octets        *string
	Zone, Policy, Zones *string
}

type query struct {
	Call       string
	After      json.RawMessage
	Before, At int64
	Start, End int64
	Last       int64
	LastStart  int64  `json:"last_start"`
	LastKey    int64  `json:"last_key"`
	Max        uint32 `json:"max_items"`
	Effort     uint32 `json:"effort"`
	From, To   int
	RowEffort  uint32   `json:"row_effort"`
	CallEffort uint64   `json:"call_effort"`
	Room       *int     `json:"room"`
	Most       int      `json:"most"`
	Group      []uint32 `json:"group"`
	Groups     int      `json:"groups"`
}

type expect struct {
	Status uint32
	Reason *uint32
	Value  json.RawMessage
}

type single struct {
	Name   string
	Open   open
	Query  *query
	Expect expect
}

type batchCall struct {
	Query  query
	Expect struct {
		Rows   []expect
		Resume *int
		Best   []*[2]int64
	}
}

type file struct {
	Version int
	TZDB    string
	Cases   []single
	Spans   []single
	Batches []struct {
		Name  string
		Rows  []open
		Calls []batchCall
	}
	Calendars []struct {
		Name   string
		Open   calendarOpen
		Expect struct {
			Status uint32
			Reason *uint32
			Line   *int
			Rows   []struct {
				Status      uint32
				Reason      *uint32
				Type        string
				UID, Method *string
				Line        int
				FaultLine   *int `json:"fault_line"`
			}
		}
		Calls []batchCall
	}
}

func load(t *testing.T) file {
	t.Helper()
	data, err := os.ReadFile("../../host/conformance.json")
	if err != nil {
		t.Fatal(err)
	}
	var lists map[string]json.RawMessage
	if err := json.Unmarshal(data, &lists); err != nil {
		t.Fatal(err)
	}
	for name := range lists {
		if !slices.Contains([]string{"version", "tzdb", "cases", "spans", "batches", "calendars"}, name) {
			t.Fatalf("a list that this test does not run: %s", name)
		}
	}
	var f file
	if err := json.Unmarshal(data, &f); err != nil {
		t.Fatal(err)
	}
	if f.Version != 1 || len(f.Cases) == 0 || len(f.Spans) == 0 || len(f.Batches) == 0 || len(f.Calendars) == 0 {
		t.Fatal("the file has another version or an empty list")
	}
	return f
}

func engine(t *testing.T) *occura.Engine {
	t.Helper()
	e, err := occura.New(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = e.Close(context.Background()) })
	return e
}

func deref(s *string) string {
	if s == nil {
		return ""
	}
	return *s
}

// options are those of a case. An empty string would be absent, so a case that
// has one cannot be passed.
func options(t *testing.T, o open) occura.Options {
	for _, s := range []*string{o.Start, o.Zone, o.Policy, o.Length} {
		if s != nil && *s == "" {
			t.Fatal("an empty argument cannot be told from an absent one")
		}
	}
	return occura.Options{Start: deref(o.Start), Zone: deref(o.Zone), Policy: deref(o.Policy), Length: deref(o.Length)}
}

func at(seconds int64) time.Time { return time.Unix(seconds, 0).UTC() }

func unix(times []time.Time) []any {
	out := []any{}
	for _, t := range times {
		out = append(out, float64(t.Unix()))
	}
	return out
}

func triple(s occura.Span) []any { return unix([]time.Time{s.Key, s.Start, s.End}) }

// ask makes the call of a case and gives the value as the file writes it.
func ask(t *testing.T, s *occura.Schedule, q query) (any, error) {
	s = s.WithEffort(q.Effort)
	start, end := at(q.Start), at(q.End)
	var after int64
	if q.After != nil {
		if err := json.Unmarshal(q.After, &after); err != nil {
			t.Fatal(err)
		}
	}
	page := func(p occura.Page, err error) (any, error) {
		var more any
		if p.More != nil {
			more = float64(p.More.Unix())
		}
		return map[string]any{"items": unix(p.Items), "more": more}, err
	}
	spans := func(p occura.SpanPage, err error) (any, error) {
		items := []any{}
		for _, item := range p.Items {
			items = append(items, triple(item))
		}
		var more any
		if p.More != nil {
			more = unix([]time.Time{p.More.Start, p.More.Key})
		}
		return map[string]any{"items": items, "more": more}, err
	}
	instant := func(found time.Time, err error) (any, error) { return float64(found.Unix()), err }
	switch q.Call {
	case "next":
		return instant(s.Next(at(after)))
	case "previous":
		return instant(s.Previous(at(q.Before)))
	case "matches":
		return s.Matches(at(q.At))
	case "between":
		return page(s.Between(start, end, q.Max))
	case "resume":
		return page(s.Resume(start, end, at(q.Last), q.Max))
	case "overlapping":
		return spans(s.Overlapping(start, end, q.Max))
	case "resume_overlapping":
		return spans(s.ResumeOverlapping(start, end, occura.Cursor{Start: at(q.LastStart), Key: at(q.LastKey)}, q.Max))
	case "end_of":
		found, ok, err := s.EndOf(start)
		if !ok {
			return nil, err
		}
		return float64(found.Unix()), err
	}
	t.Fatalf("unknown call %q", q.Call)
	return nil, nil
}

func checkError(t *testing.T, err error, status uint32, reason *uint32) {
	t.Helper()
	if status == 0 {
		if err != nil {
			t.Fatalf("got %v, want a value", err)
		}
		return
	}
	var failed *occura.Error
	if !errors.As(err, &failed) {
		t.Fatalf("got %v, want status %d", err, status)
	}
	if uint32(failed.Status) != status {
		t.Fatalf("got status %d (%v), want %d", failed.Status, err, status)
	}
	if reason != nil && failed.Reason != *reason {
		t.Fatalf("got reason %d, want %d", failed.Reason, *reason)
	}
}

func equalValue(t *testing.T, got any, want json.RawMessage) {
	t.Helper()
	var value any
	if err := json.Unmarshal(want, &value); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(got, value) {
		t.Fatalf("got %v, want %v", got, value)
	}
}

func TestSingleCalls(t *testing.T) {
	f := load(t)
	e := engine(t)
	if versions, err := e.Versions(); err != nil || versions.TZDB != f.TZDB {
		t.Logf("the file is for tzdb %s, the module has %v (%v)", f.TZDB, versions.TZDB, err)
	}
	for _, c := range append(f.Cases, f.Spans...) {
		t.Run(c.Name, func(t *testing.T) {
			s, err := e.Open(c.Open.Format, c.Open.Text, options(t, c.Open))
			if c.Query == nil {
				checkError(t, err, c.Expect.Status, c.Expect.Reason)
				if err == nil {
					t.Fatal("open did not fail")
				}
				return
			}
			checkError(t, err, 0, nil)
			defer s.Close()
			got, err := ask(t, s, *c.Query)
			checkError(t, err, c.Expect.Status, c.Expect.Reason)
			// A value of end_of that is null is absent from the raw message.
			if c.Expect.Status == 0 {
				if c.Expect.Value == nil {
					c.Expect.Value = json.RawMessage("null")
				}
				equalValue(t, got, c.Expect.Value)
			}
		})
	}
}

// runCalls makes the batch calls of a batch or a calendar of the file.
func runCalls(t *testing.T, b *occura.Batch, calls []batchCall) {
	ctx := context.Background()
	var best occura.Best
	for n, c := range calls {
		q := c.Query
		opts := []occura.BatchOption{occura.Rows(q.From, q.To), occura.Effort(q.RowEffort), occura.CallEffort(q.CallEffort)}
		if q.Room != nil {
			opts = append(opts, occura.Room(*q.Room))
		}
		var after time.Time
		if len(q.After) > 0 && q.After[0] == '[' {
			var each []int64
			if err := json.Unmarshal(q.After, &each); err != nil {
				t.Fatal(err)
			}
			times := []time.Time{}
			for _, s := range each {
				times = append(times, at(s))
			}
			opts = append(opts, occura.AfterEach(times))
		} else if q.After != nil {
			var one int64
			if err := json.Unmarshal(q.After, &one); err != nil {
				t.Fatal(err)
			}
			after = at(one)
		} else {
			after = at(0)
		}
		var status []occura.Status
		var reason []uint32
		var resume int
		var value func(i int) any
		var err error
		answers := func(a occura.Answers) {
			status, reason, resume = a.Status, a.Reason, a.Resume
			value = func(i int) any { return float64(a.Time[i].Unix()) }
		}
		window := func(w occura.Window) { status, reason, resume = w.Status, w.Reason, w.Resume }
		switch q.Call {
		case "next":
			var a occura.Answers
			a, err = b.Next(ctx, after, opts...)
			answers(a)
		case "earliest":
			var a occura.Answers
			a, best, err = b.Earliest(ctx, after, q.Most, best, opts...)
			answers(a)
		case "least":
			var a occura.Answers
			a, best, err = b.Least(ctx, after, q.Group, q.Groups, best, opts...)
			answers(a)
		case "due":
			var d occura.Due
			d, err = b.Due(ctx, at(q.Start), at(q.End), q.Max, opts...)
			window(d.Window)
			value = func(i int) any {
				times := []time.Time{}
				for _, p := range d.Pairs {
					if p.Row == q.From+i {
						times = append(times, p.Time)
					}
				}
				var more any
				if d.More[i] {
					more = float64(times[len(times)-1].Unix())
				}
				return map[string]any{"items": unix(times), "more": more}
			}
		case "spans":
			var s occura.Spans
			s, err = b.Spans(ctx, at(q.Start), at(q.End), q.Max, opts...)
			window(s.Window)
			value = func(i int) any {
				items := []any{}
				var last occura.Span
				for _, entry := range s.Entries {
					if entry.Row == q.From+i {
						items = append(items, triple(entry.Span))
						last = entry.Span
					}
				}
				var more any
				if s.More[i] {
					more = unix([]time.Time{last.Start, last.Key})
				}
				return map[string]any{"items": items, "more": more}
			}
		default:
			t.Fatalf("unknown batch call %q", q.Call)
		}
		if err != nil {
			t.Fatalf("call %d: %v", n, err)
		}
		if len(status) != len(c.Expect.Rows) {
			t.Fatalf("call %d: %d rows, want %d", n, len(status), len(c.Expect.Rows))
		}
		for i, want := range c.Expect.Rows {
			if uint32(status[i]) != want.Status || (want.Reason != nil && reason[i] != *want.Reason) {
				t.Fatalf("call %d row %d: status %d reason %d, want %d", n, i, status[i], reason[i], want.Status)
			}
			if want.Status == 0 {
				equalValue(t, value(i), want.Value)
			}
		}
		if want := c.Expect.Resume; (want == nil && resume != -1) || (want != nil && resume != *want) {
			t.Fatalf("call %d: resume %d, want %v", n, resume, want)
		}
		if c.Expect.Best != nil {
			var got []*[2]int64
			for i, row := range best.Row {
				if row == occura.NoRow {
					got = append(got, nil)
				} else {
					got = append(got, &[2]int64{int64(row), best.Time[i].Unix()})
				}
			}
			if len(got) != len(c.Expect.Best) || (len(got) > 0 && !reflect.DeepEqual(got, c.Expect.Best)) {
				w, _ := json.Marshal(c.Expect.Best)
				g, _ := json.Marshal(got)
				t.Fatalf("call %d: best %s, want %s", n, g, w)
			}
		}
	}
}

func TestBatches(t *testing.T) {
	f := load(t)
	e := engine(t)
	for _, c := range f.Batches {
		rows := []occura.Row{}
		for _, r := range c.Rows {
			rows = append(rows, occura.Row{Format: r.Format, Text: r.Text, Options: options(t, r)})
		}
		for name, openBatch := range map[string]func([]occura.Row) (*occura.Batch, error){
			"kept": e.OpenBatch, "streamed": e.OpenStream,
		} {
			t.Run(c.Name+"/"+name, func(t *testing.T) {
				b, err := openBatch(rows)
				if err != nil {
					t.Fatal(err)
				}
				defer b.Close()
				runCalls(t, b, c.Calls)
			})
		}
	}
}

func optionalText(t *testing.T, got string, found bool, err error, want *string) {
	t.Helper()
	if err != nil || found != (want != nil) || got != deref(want) {
		t.Fatalf("got %q %v %v, want %v", got, found, err, want)
	}
}

func TestCalendars(t *testing.T) {
	f := load(t)
	e := engine(t)
	for _, c := range f.Calendars {
		t.Run(c.Name, func(t *testing.T) {
			var text []byte
			if c.Open.Octets != nil {
				var err error
				if text, err = hex.DecodeString(*c.Open.Octets); err != nil {
					t.Fatal(err)
				}
			} else {
				text = []byte(*c.Open.Text)
			}
			calendar, err := e.OpenCalendar(text, occura.CalendarOptions{
				Zone: deref(c.Open.Zone), Policy: deref(c.Open.Policy), Zones: deref(c.Open.Zones),
			})
			checkError(t, err, c.Expect.Status, c.Expect.Reason)
			if c.Expect.Status != 0 {
				var failed *occura.Error
				errors.As(err, &failed)
				want := 0
				if c.Expect.Line != nil {
					want = *c.Expect.Line
				}
				if failed.Line != want {
					t.Fatalf("line %d, want %d", failed.Line, want)
				}
				return
			}
			defer calendar.Close()
			if calendar.Len() != len(c.Expect.Rows) {
				t.Fatalf("%d rows, want %d", calendar.Len(), len(c.Expect.Rows))
			}
			for i, want := range c.Expect.Rows {
				s, err := calendar.Row(i)
				checkError(t, err, want.Status, want.Reason)
				if s != nil {
					s.Close()
				}
				kind, err := calendar.Kind(i)
				if err != nil || kind != want.Type {
					t.Fatalf("row %d: kind %q %v", i, kind, err)
				}
				uid, found, err := calendar.UID(i)
				optionalText(t, uid, found, err, want.UID)
				method, found, err := calendar.Method(i)
				optionalText(t, method, found, err, want.Method)
				line, err := calendar.Line(i)
				if err != nil || line != want.Line {
					t.Fatalf("row %d: line %d %v, want %d", i, line, err, want.Line)
				}
				fault := 0
				if want.FaultLine != nil {
					fault = *want.FaultLine
				}
				if got, err := calendar.FaultLine(i); err != nil || got != fault {
					t.Fatalf("row %d: fault line %d %v, want %d", i, got, err, fault)
				}
			}
			runCalls(t, &calendar.Batch, c.Calls)
		})
	}
}
