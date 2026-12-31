package occura_test

import (
	"context"
	"errors"
	"fmt"
	"reflect"
	"sync"
	"testing"
	"time"

	occura "github.com/chaptersix/occura/bindings/go"
)

func ExampleOpen() {
	daily, err := occura.Open("cron-kubernetes", "30 1 * * *", occura.Options{Zone: "America/New_York"})
	if err != nil {
		panic(err)
	}
	defer daily.Close()
	next, err := daily.Next(time.Date(2025, 11, 2, 5, 30, 0, 0, time.UTC))
	fmt.Println(next, err)
	// Output: 2025-11-02 06:30:00 +0000 UTC <nil>
}

func ExampleOpenTemporalSpec() {
	noon := occura.TemporalCalendar{
		Second: []occura.Range{{}}, Minute: []occura.Range{{}}, Hour: []occura.Range{{Start: 12}},
		DayOfMonth: []occura.Range{{Start: 1, End: 31}}, Month: []occura.Range{{Start: 1, End: 12}},
		DayOfWeek: []occura.Range{{Start: 1, End: 5}}, Comment: "weekdays",
	}
	weekdays, err := occura.OpenTemporalSpec(
		occura.TemporalSpec{Calendars: []occura.TemporalCalendar{noon}},
		occura.Options{Zone: "Europe/London"})
	if err != nil {
		panic(err)
	}
	defer weekdays.Close()
	next, err := weekdays.Next(time.Date(2027, 1, 1, 0, 0, 0, 0, time.UTC))
	fmt.Println(next, err)
	// Output: 2027-01-01 12:00:00 +0000 UTC <nil>
}

func TestTemporalSpec(t *testing.T) {
	e := engine(t)
	s, err := e.OpenTemporalSpec(occura.TemporalSpec{
		Intervals: []occura.Interval{{Every: 3600, Phase: 60}},
		Start:     at(3660), End: at(7260),
	}, occura.Options{})
	if err != nil {
		t.Fatal(err)
	}
	page, err := s.Between(at(0), at(100_000), 10)
	if err != nil || !reflect.DeepEqual(page.Items, []time.Time{at(3660), at(7260)}) {
		t.Fatal(page, err)
	}
	cron, err := e.OpenTemporalSpec(occura.TemporalSpec{CronStrings: []string{"0 12 * * *"}}, occura.Options{})
	if err != nil {
		t.Fatal(err)
	}
	if next, err := cron.Next(at(0)); err != nil || !next.Equal(at(43_200)) {
		t.Fatal(next, err)
	}
	_, err = e.OpenTemporalSpec(occura.TemporalSpec{Intervals: []occura.Interval{{}}}, occura.Options{})
	if !errors.Is(err, occura.Invalid) {
		t.Fatal(err)
	}
}

func rows(n int) []occura.Row {
	out := make([]occura.Row, n)
	for i := range out {
		out[i] = occura.Row{Format: "cron-kubernetes", Text: fmt.Sprintf("%d %d * * *", i%60, i%24)}
	}
	return out
}

// doneAfter is a context that is done from its given look on.
type doneAfter struct {
	context.Context
	looks int
}

func (d *doneAfter) Err() error {
	if d.looks == 0 {
		return context.Canceled
	}
	d.looks--
	return nil
}

func TestCancellation(t *testing.T) {
	e := engine(t)
	b, err := e.OpenBatch(rows(1000))
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	whole, err := b.Next(ctx, at(0))
	if err != nil || whole.Resume != -1 {
		t.Fatal(whole.Resume, err)
	}
	done, cancel := context.WithCancel(ctx)
	cancel()
	none, err := b.Next(done, at(0))
	if !errors.Is(err, context.Canceled) || none.Resume != 0 || none.Status[0] != occura.NotAttempted {
		t.Fatal(none.Resume, err)
	}
	part, err := b.Next(&doneAfter{ctx, 2}, at(0))
	if !errors.Is(err, context.Canceled) || part.Resume != 512 {
		t.Fatal(part.Resume, err)
	}
	rest, err := b.Next(ctx, at(0), occura.Rows(part.Resume, b.Len()))
	if err != nil || !reflect.DeepEqual(append(part.Time[:512:512], rest.Time...), whole.Time) {
		t.Fatal("the parts differ from the whole", err)
	}
	for name, call := range map[string]func(context.Context) (occura.Window, error){
		"due": func(ctx context.Context) (occura.Window, error) {
			d, err := b.Due(ctx, at(0), at(86_400), 1)
			return d.Window, err
		},
		"spans": func(ctx context.Context) (occura.Window, error) {
			s, err := b.Spans(ctx, at(0), at(86_400), 1)
			return s.Window, err
		},
	} {
		w, err := call(&doneAfter{ctx, 1})
		if !errors.Is(err, context.Canceled) || w.Resume != 256 || w.Status[256] != occura.NotAttempted {
			t.Fatal(name, w.Resume, err)
		}
	}
}

// The module answers a few rows at a time, and the parts are one whole, also at
// a limit of the call or of its room.
func TestLimitsAcrossParts(t *testing.T) {
	e := engine(t)
	b, err := e.OpenBatch(rows(1000))
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	a, err := b.Next(ctx, at(0), occura.Effort(1000), occura.CallEffort(600_500))
	if err != nil || a.Resume != 600 || a.Status[599] != 0 || a.Status[600] != occura.NotAttempted {
		t.Fatal(a.Resume, err)
	}
	// Two items of each row, so room for 601 is 300 rows and one item.
	for _, room := range []int{2, 3, 511, 512, 513, 601, 2000, 2001} {
		d, err := b.Due(ctx, at(0), at(2*86_400), 2, occura.Room(room))
		want := room / 2
		if want >= b.Len() {
			want = -1
		}
		written := min(room/2, b.Len())
		if err != nil || d.Resume != want || len(d.Pairs) != 2*written {
			t.Fatal(room, d.Resume, len(d.Pairs), err)
		}
	}
	// One item of each row and a maximum of three, so the room that is left
	// after a part is less than the maximum and more than one row needs.
	for _, room := range []int{255, 256, 257, 258, 511, 700, 999, 1000} {
		d, err := b.Due(ctx, at(0), at(86_400), 3, occura.Room(room))
		want := room
		if want >= b.Len() {
			want = -1
		}
		if err != nil || d.Resume != want || len(d.Pairs) != min(room, b.Len()) {
			t.Fatal(room, d.Resume, len(d.Pairs), err)
		}
	}
	if _, err := b.Due(ctx, at(0), at(86_400), 5, occura.Room(4)); !errors.Is(err, occura.Invalid) {
		t.Fatal(err)
	}
	if _, err := b.Next(ctx, at(0), occura.Rows(5, 1001)); !errors.Is(err, occura.Invalid) {
		t.Fatal(err)
	}
}

func TestHandlesAndConcurrency(t *testing.T) {
	e := engine(t)
	s, err := e.Open("cron-vixie", "0 0 * * *", occura.Options{})
	if err != nil {
		t.Fatal(err)
	}
	var wait sync.WaitGroup
	for range 8 {
		wait.Add(1)
		go func() {
			defer wait.Done()
			for range 100 {
				if next, err := s.Next(at(0)); err != nil || !next.Equal(at(86_400)) {
					t.Error(next, err)
				}
			}
		}()
	}
	wait.Wait()
	if _, err := s.Next(time.Unix(0, 1)); err == nil {
		t.Fatal("a fraction of a second")
	}
	s.Close()
	s.Close()
	if _, err := s.Next(at(0)); !errors.Is(err, occura.ClosedHandle) {
		t.Fatal(err)
	}
	message, err := e.Message(occura.Invalid, 166)
	if err != nil || message != "invalid: expected five fields" {
		t.Fatal(message, err)
	}
}

func TestCalendarRows(t *testing.T) {
	e := engine(t)
	calendar, err := e.OpenCalendar([]byte("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"+
		"BEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=America/New_York:20240603T120000\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\n"+
		"BEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID;TZID=America/New_York:20240610T120000\r\nDTSTART;TZID=America/New_York:20240610T150000\r\nEND:VEVENT\r\n"+
		"END:VCALENDAR\r\n"), occura.CalendarOptions{})
	if err != nil {
		t.Fatal(err)
	}
	versions, err := e.Versions()
	if err != nil {
		t.Fatal(err)
	}
	zones, err := calendar.ZoneVersions(0)
	if err != nil || !reflect.DeepEqual(zones, []occura.ZoneVersion{{Name: "America/New_York", Version: versions.TZDB}}) {
		t.Fatal(zones, err)
	}
	row, err := calendar.Row(0)
	if err != nil {
		t.Fatal(err)
	}
	keys, err := row.Unmatched()
	if err != nil || !reflect.DeepEqual(keys, []time.Time{at(1_718_035_200)}) {
		t.Fatal(keys, err)
	}
}
