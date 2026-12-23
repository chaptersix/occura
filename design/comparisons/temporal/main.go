// Command temporal records the nominal times that the Temporal server's own
// scheduler package computes for generated ScheduleSpecs, so that the Rust
// library can be compared against them. No server logic is reimplemented here.
//
// Pinned: go.temporal.io/server v1.33.0 (service/worker/scheduler),
// Go 1.27.5, and the tzdata shipped with that toolchain (IANA 2026c,
// lib/time/zoneinfo.zip; the exact version is printed when the program runs).
// ZONEINFO is pointed at that zip so host zoneinfo is never consulted.
//
// Output, one JSON case per line:
//
//	../../results/temporal-server-1.33.0.jsonl            regular cases
//	../../results/temporal-server-1.33.0-irregular.jsonl  suspected deviations
//	../../results/temporal-server-1.33.0-cron.jsonl       cron strings, evaluated
//	../../results/temporal-server-1.33.0-cron-text.jsonl  cron strings, accepted or rejected
//
// Ranges are raw protobuf [start,end,step]; intervals are [interval,phase]
// seconds; times are successive GetNextTime(...).Nominal values in Unix
// seconds; "exhausted" means the server returned the zero time.
// Jitter is never set. All randomness comes from fixed PCG seeds.
//
// The two cron files (cron.go, crontext.go) add:
//
//	"cron"       ScheduleSpec.cron_string as sent, one to three strings
//	"canonical"  what CompiledSpec.CanonicalForm() holds after the server has
//	             compiled those strings: "zone" is its timezone_name,
//	             "calendars" every structured_calendar and "intervals" every
//	             interval as [interval,phase] in NANOSECONDS. The structured
//	             members that were sent come first, unchanged. A year field of
//	             "*" is an empty list. Exclusions are not repeated.
//
// The server accepts every case of the first file. "zone" is the
// timezone_name as sent, so it is empty when only a CRON_TZ= prefix names the
// zone; canonical.zone is the zone used. "intervals" beside "cron" is still in
// seconds.
//
// The second file has only cron strings and a zone. "note" names the generator
// class. "error" is the text of the NewCompiledSpec error, or null. For a
// rejected case "canonical" is null, "times" is empty and "exhausted" is false.
// (zone, cron) pairs are unique in it.
//
// Regenerate (run from design/comparisons/temporal):
//
//	GOTOOLCHAIN=go1.27.5 go run .
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"math/rand/v2"
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"time"
	_ "time/tzdata"

	schedulepb "go.temporal.io/api/schedule/v1"
	"go.temporal.io/server/service/worker/scheduler"
	"google.golang.org/protobuf/types/known/durationpb"
	"google.golang.org/protobuf/types/known/timestamppb"
)

const (
	maxTimes = 12
	day      = int64(86400)
)

type rng3 = [3]int32

type calendar struct {
	Second     []rng3 `json:"second"`
	Minute     []rng3 `json:"minute"`
	Hour       []rng3 `json:"hour"`
	DayOfMonth []rng3 `json:"day_of_month"`
	Month      []rng3 `json:"month"`
	Year       []rng3 `json:"year"`
	DayOfWeek  []rng3 `json:"day_of_week"`
}

type testCase struct {
	Zone      string     `json:"zone"`
	Calendars []calendar `json:"calendars"`
	Intervals [][2]int64 `json:"intervals"`
	Excludes  []calendar `json:"excludes"`
	Start     *int64     `json:"start"`
	End       *int64     `json:"end"`
	After     int64      `json:"after"`
	Times     []int64    `json:"times"`
	Exhausted bool       `json:"exhausted"`
}

var builder = scheduler.NewSpecBuilder(func() int { return 0 }, func() int { return 0 })

func ranges(in []rng3) []*schedulepb.Range {
	out := make([]*schedulepb.Range, len(in))
	for i, r := range in {
		out[i] = &schedulepb.Range{Start: r[0], End: r[1], Step: r[2]}
	}
	return out
}

func calendars(in []calendar) []*schedulepb.StructuredCalendarSpec {
	out := make([]*schedulepb.StructuredCalendarSpec, len(in))
	for i, c := range in {
		out[i] = &schedulepb.StructuredCalendarSpec{
			Second: ranges(c.Second), Minute: ranges(c.Minute), Hour: ranges(c.Hour),
			DayOfMonth: ranges(c.DayOfMonth), Month: ranges(c.Month),
			Year: ranges(c.Year), DayOfWeek: ranges(c.DayOfWeek),
		}
	}
	return out
}

// message builds the protobuf spec of a case, with cron strings beside its
// structured members.
func (c *testCase) message(cron []string) *schedulepb.ScheduleSpec {
	spec := &schedulepb.ScheduleSpec{
		StructuredCalendar:        calendars(c.Calendars),
		ExcludeStructuredCalendar: calendars(c.Excludes),
		CronString:                cron,
		TimezoneName:              c.Zone,
	}
	for _, iv := range c.Intervals {
		spec.Interval = append(spec.Interval, &schedulepb.IntervalSpec{
			Interval: durationpb.New(time.Duration(iv[0]) * time.Second),
			Phase:    durationpb.New(time.Duration(iv[1]) * time.Second),
		})
	}
	if c.Start != nil {
		spec.StartTime = timestamppb.New(time.Unix(*c.Start, 0))
	}
	if c.End != nil {
		spec.EndTime = timestamppb.New(time.Unix(*c.End, 0))
	}
	return spec
}

// nominal returns up to maxTimes successive nominal times after a cursor, and
// whether the server then reported that there are no more.
func nominal(compiled *scheduler.CompiledSpec, cursor int64) ([]int64, bool) {
	times := []int64{}
	after := time.Unix(cursor, 0).UTC()
	for len(times) < maxTimes {
		res, err := compiled.GetNextTime("", after)
		if err != nil {
			panic(err)
		}
		if res.Nominal.IsZero() {
			return times, true
		}
		times = append(times, res.Nominal.Unix())
		after = res.Nominal
	}
	return times, false
}

func (c *testCase) run() {
	compiled, err := builder.NewCompiledSpec(c.message(nil))
	if err != nil {
		panic(fmt.Sprintf("invalid generated spec %+v: %v", *c, err))
	}
	c.Times, c.Exhausted = nominal(compiled, c.After)
}

// ---- generator ----

type gen struct{ *rand.Rand }

func newGen(seed uint64) gen { return gen{rand.New(rand.NewPCG(seed, 0x7465_6d70_6f72_616c))} }

func (g gen) chance(percent int) bool { return g.IntN(100) < percent }
func (g gen) between(lo, hi int) int  { return lo + g.IntN(hi-lo+1) }
func (g gen) i64(lo, hi int64) int64  { return lo + g.Int64N(hi-lo+1) }

func pick[T any](g gen, v ...T) T { return v[g.IntN(len(v))] }

func full(lo, hi int) []rng3 { return []rng3{{int32(lo), int32(hi), 1}} }
func one(v int) []rng3       { return []rng3{{int32(v), 0, 0}} }

func listOf(v ...int) []rng3 {
	out := []rng3{}
	for _, x := range v {
		out = append(out, rng3{int32(x), 0, 0})
	}
	return out
}

func (g gen) single(lo, hi int) []rng3 {
	v := int32(g.between(lo, hi))
	if g.chance(20) {
		return []rng3{{v, v, 0}}
	}
	return []rng3{{v, 0, int32(pick(g, 0, 0, 0, 1, 7))}}
}

func (g gen) span(lo, hi int) rng3 {
	a := g.between(lo, hi)
	return rng3{int32(a), int32(g.between(a, hi)), int32(pick(g, 0, 1))}
}

func (g gen) stepped(lo, hi int) []rng3 {
	a := g.between(lo, lo+(hi-lo)/3)
	b := hi
	if g.chance(40) {
		b = g.between(a, hi)
	}
	s := pick(g, 2, 3, 5, 7, 10, 15)
	if g.chance(10) {
		s = hi - lo + g.between(1, 40) // larger than the span
	}
	return []rng3{{int32(a), int32(b), int32(s)}}
}

func (g gen) list(lo, hi int) []rng3 {
	out := []rng3{}
	for range g.between(2, 4) {
		switch g.IntN(4) {
		case 0:
			r := g.span(lo, hi)
			r[2] = int32(g.between(1, 4))
			out = append(out, r)
		case 1:
			out = append(out, g.span(lo, hi))
		default:
			out = append(out, g.single(lo, hi)[0])
		}
	}
	return out
}

// field picks a shape; the weights are single, stepped, range, list (rest full).
func (g gen) field(lo, hi, single, stepped, span, list int) []rng3 {
	n := g.IntN(100)
	switch {
	case n < single:
		return g.single(lo, hi)
	case n < single+stepped:
		return g.stepped(lo, hi)
	case n < single+stepped+span:
		return []rng3{g.span(lo, hi)}
	case n < single+stepped+span+list:
		return g.list(lo, hi)
	}
	if g.chance(25) {
		return []rng3{{int32(lo), int32(hi), 0}}
	}
	return full(lo, hi)
}

func (g gen) years(around int) []rng3 {
	clamp := func(y int) int { return min(max(y, 2000), 2100) }
	switch g.IntN(4) {
	case 0:
		return one(clamp(around + g.between(0, 3)))
	case 1:
		a := clamp(around + g.between(-2, 2))
		return []rng3{{int32(a), int32(clamp(a + g.between(0, 8))), int32(pick(g, 0, 1, 2, 4))}}
	case 2:
		return listOf(clamp(around), clamp(around+g.between(1, 3)), clamp(around+g.between(4, 20)))
	}
	return []rng3{{int32(g.between(2000, 2100)), 0, 0}, {int32(clamp(around + 1)), 2100, int32(g.between(1, 9))}}
}

// calendar generates one calendar; nearChange biases hours to the small ones
// where offset changes usually happen.
func (g gen) calendar(year int, nearChange bool) calendar {
	c := calendar{
		Second:     g.field(0, 59, 80, 3, 5, 7),
		Minute:     g.field(0, 59, 62, 14, 8, 9),
		Hour:       g.field(0, 23, 52, 10, 12, 12),
		DayOfMonth: full(1, 31),
		Month:      full(1, 12),
		Year:       []rng3{},
		DayOfWeek:  full(0, 6),
	}
	if g.chance(55) {
		c.Second = pick(g, one(0), []rng3{{0, 0, 0}}, one(0), one(30))
	}
	if nearChange && g.chance(45) {
		c.Hour = pick(g, one(0), one(1), one(2), one(3), []rng3{{0, 3, 0}}, listOf(1, 2, 3), listOf(23, 0, 2))
	}
	switch n := g.IntN(100); {
	case n < 55: // daily
	case n < 68: // weekly
		c.DayOfWeek = g.field(0, 6, 55, 10, 20, 15)
	case n < 80: // monthly
		c.DayOfMonth = g.field(1, 31, 55, 10, 15, 20)
	case n < 85: // day 31 / end of month
		c.DayOfMonth = pick(g, one(31), one(30), []rng3{{29, 31, 0}})
	case n < 89: // 29 February
		c.DayOfMonth, c.Month = one(29), one(2)
	case n < 95:
		c.Month = g.field(1, 12, 40, 20, 20, 20)
		c.DayOfMonth = g.field(1, 31, 40, 10, 10, 10)
	default: // conjunction of everything
		c.Month = g.field(1, 12, 20, 20, 20, 20)
		c.DayOfMonth = g.field(1, 31, 10, 20, 30, 20)
		c.DayOfWeek = g.field(0, 6, 40, 20, 20, 20)
	}
	if g.chance(12) {
		c.Year = g.years(year)
	}
	return c
}

func (g gen) interval() [2]int64 {
	var iv int64
	switch g.IntN(6) {
	case 0:
		iv = g.i64(1, 59)
	case 1:
		iv = pick[int64](g, 60, 300, 600, 900, 1800, 3600, 7200, 86400, 604800, 2592000)
	case 2:
		iv = g.i64(60, 3600)
	case 3:
		iv = g.i64(3600, day)
	case 4:
		iv = g.i64(day, 30*day)
	default:
		iv = pick[int64](g, 1, 2, 7, 90, 5400, 43200)
	}
	var phase int64
	if g.chance(60) {
		phase = g.i64(0, iv-1)
	}
	return [2]int64{iv, phase}
}

// values expands raw ranges the way the server reads them, only so that the
// generator can avoid exclusions that remove nearly every candidate.
func values(in []rng3) map[int]bool {
	out := map[int]bool{}
	for _, r := range in {
		s := int(max(r[2], 1))
		for v := int(r[0]); v <= int(max(r[0], r[1])); v += s {
			out[v] = true
		}
	}
	return out
}

// exclusion returns one exclusion calendar that is safe for c, or false.
func (g gen) exclusion(c *testCase) (calendar, bool) {
	var density float64 // candidates per second
	for _, cal := range c.Calendars {
		density += float64(len(values(cal.Second))*len(values(cal.Minute))*len(values(cal.Hour))) / 86400
	}
	for _, iv := range c.Intervals {
		density += 1 / float64(iv[0])
	}
	spares := func(f func(calendar) []rng3, v int) bool {
		for _, cal := range c.Calendars {
			set := values(f(cal))
			delete(set, v)
			if len(set) == 0 {
				return false
			}
		}
		return true
	}
	ex := calendar{
		Second: full(0, 59), Minute: full(0, 59), Hour: full(0, 23),
		DayOfMonth: full(1, 31), Month: full(1, 12), Year: []rng3{}, DayOfWeek: full(0, 6),
	}
	const limit = 20000
	for range 20 {
		e := ex
		var length float64
		var ok bool
		switch g.IntN(7) {
		case 0:
			v := g.between(0, 6)
			e.DayOfWeek, length = one(v), 86400
			ok = spares(func(c calendar) []rng3 { return c.DayOfWeek }, v)
			if g.chance(30) && ok { // weekend
				e.DayOfWeek, length = listOf(0, 6), 2*86400
				ok = spares(func(c calendar) []rng3 { return c.DayOfWeek }, 0) && spares(func(c calendar) []rng3 { return c.DayOfWeek }, 6)
				for _, cal := range c.Calendars {
					set := values(cal.DayOfWeek)
					delete(set, 0)
					delete(set, 6)
					ok = ok && len(set) > 0
				}
			}
		case 1, 2:
			v := pick(g, 0, 1, 2, 3, 9, 12, 17, g.between(0, 23))
			e.Hour, length = one(v), 3600
			ok = spares(func(c calendar) []rng3 { return c.Hour }, v)
		case 3:
			v := g.between(1, 12)
			e.Month, length = one(v), 31*86400
			ok = spares(func(c calendar) []rng3 { return c.Month }, v)
		case 4:
			v := pick(g, 0, 15, 30, g.between(0, 59))
			e.Minute, length = one(v), 60
			ok = spares(func(c calendar) []rng3 { return c.Minute }, v)
		case 5:
			v := g.between(1, 31)
			e.DayOfMonth, length = one(v), 86400
			ok = spares(func(c calendar) []rng3 { return c.DayOfMonth }, v)
		case 6: // a narrow slot on a few dates
			e.Hour = one(g.between(0, 23))
			e.DayOfMonth = []rng3{g.span(1, 14)}
			length, ok = 14*3600, true
			ok = spares(func(c calendar) []rng3 { return c.Hour }, int(e.Hour[0][0]))
			if g.chance(40) {
				e.Year = []rng3{{2001, 2037, 0}}
			}
		}
		if ok && length*density < limit {
			return e, true
		}
	}
	return ex, false
}

func unix(y int, m time.Month, d int) int64 { return time.Date(y, m, d, 0, 0, 0, 0, time.UTC).Unix() }

var floor1971 = unix(1971, 6, 1)

// changes lists the offset changes of a zone, found by scanning hour by hour.
func changes(zone string, from, to int) []int64 {
	loc, err := time.LoadLocation(zone)
	if err != nil {
		panic(err)
	}
	var out []int64
	_, prev := time.Unix(unix(from, 1, 1), 0).In(loc).Zone()
	for t := unix(from, 1, 1); t < unix(to+1, 1, 1); t += 3600 {
		_, off := time.Unix(t, 0).In(loc).Zone()
		if off != prev {
			out = append(out, t)
			prev = off
		}
	}
	return out
}

func ptr(v int64) *int64 { return &v }

func (g gen) bounds(c *testCase) {
	offset := func() int64 {
		return pick(g, g.i64(0, 120), g.i64(0, 2*day), g.i64(0, 40*day), g.i64(0, 900*day))
	}
	mode := g.IntN(3)
	if mode != 1 {
		s := c.After + offset()
		if g.chance(30) {
			s = c.After - offset()
		}
		if len(c.Intervals) > 0 {
			s = max(s, floor1971)
		}
		c.Start = ptr(s)
	}
	if mode != 0 {
		base := c.After
		if c.Start != nil {
			base = max(base, *c.Start)
		}
		e := base + offset()
		if g.chance(5) {
			e = c.After - g.i64(0, day)
		}
		c.End = ptr(e)
	}
}

func regular() []testCase {
	g := newGen(1)
	zones := []string{"", "America/New_York", "Europe/London", "Australia/Sydney", "Asia/Kolkata", "America/Sao_Paulo"}
	trans := map[string][]int64{}
	for _, z := range zones[1:] {
		trans[z] = changes(z, 2001, 2037)
		fmt.Printf("%s: %d offset changes 2001-2037\n", z, len(trans[z]))
	}
	var out []testCase
	for i := range 2500 {
		c := testCase{Zone: zones[i%len(zones)], Calendars: []calendar{}, Intervals: [][2]int64{}, Excludes: []calendar{}}
		block := 0 // main
		switch {
		case i >= 2350:
			block = 2 // 1971-1999
		case i >= 2200:
			block = 1 // 2099-2100
		}
		near := false
		switch block {
		case 0:
			c.After = g.i64(unix(2001, 1, 2), unix(2037, 12, 1))
			if t := trans[c.Zone]; len(t) > 0 && g.chance(72) {
				c.After = t[g.IntN(len(t))] + g.i64(-36*3600, 36*3600)
				if g.chance(30) { // close to the change itself
					c.After = t[g.IntN(len(t))] + g.i64(-7200, 7200)
				}
				near = true
			}
		case 1:
			c.After = g.i64(unix(2099, 1, 1), unix(2100, 12, 31))
			if g.chance(35) {
				c.After = unix(2100, 12, 31) + g.i64(-3*day, 2*day)
			}
		case 2:
			c.After = g.i64(floor1971, unix(2000, 1, 1)-1)
			if g.chance(25) {
				c.After = unix(2000, 1, 1) - g.i64(0, 3*day)
			}
		}
		year := time.Unix(c.After, 0).UTC().Year()
		kind := g.IntN(100) // <65 calendars, <80 intervals, else both
		if kind < 65 || kind >= 80 {
			for range pick(g, 1, 1, 1, 2, 2, 3) {
				c.Calendars = append(c.Calendars, g.calendar(year, near))
			}
		}
		if kind >= 65 {
			for range pick(g, 1, 1, 1, 2, 3) {
				c.Intervals = append(c.Intervals, g.interval())
			}
		}
		if g.chance(35) {
			for range pick(g, 1, 1, 2) {
				if e, ok := g.exclusion(&c); ok {
					// Two exclusions together could cover a small field; keep
					// the second only if it is of a different kind.
					if len(c.Excludes) == 0 || g.compatible(&c, c.Excludes[0], e) {
						c.Excludes = append(c.Excludes, e)
					}
				}
			}
		}
		if g.chance(25) {
			g.bounds(&c)
		}
		out = append(out, c)
	}
	return out
}

// compatible reports whether excluding both a and b still leaves every calendar
// with values in every field.
func (g gen) compatible(c *testCase, a, b calendar) bool {
	fields := []func(calendar) []rng3{
		func(c calendar) []rng3 { return c.Minute },
		func(c calendar) []rng3 { return c.Hour },
		func(c calendar) []rng3 { return c.DayOfMonth },
		func(c calendar) []rng3 { return c.Month },
		func(c calendar) []rng3 { return c.DayOfWeek },
	}
	for _, f := range fields {
		for _, cal := range c.Calendars {
			set := values(f(cal))
			size := len(values(f(calendar{
				Minute: full(0, 59), Hour: full(0, 23), DayOfMonth: full(1, 31),
				Month: full(1, 12), DayOfWeek: full(0, 6),
			})))
			for _, ex := range []calendar{a, b} {
				if len(values(f(ex))) < size/2 {
					for v := range values(f(ex)) {
						delete(set, v)
					}
				}
			}
			if len(set) == 0 {
				return false
			}
		}
	}
	return true
}

func (g gen) irregularCalendar() calendar {
	c := calendar{
		Second: one(0), Minute: one(0), Hour: full(0, 23),
		DayOfMonth: full(1, 31), Month: full(1, 12), Year: []rng3{}, DayOfWeek: full(0, 6),
	}
	switch g.IntN(8) {
	case 0:
		c.Minute = listOf(0, 15, 30, 45)
	case 1:
		c.Minute = []rng3{{0, 59, int32(pick(g, 1, 5, 10))}}
	case 2:
		c.Minute = pick(g, one(0), one(15), one(30), one(45))
	case 3: // sparse daily in the small hours
		c.Hour = one(pick(g, 0, 1, 2, 3))
		c.Minute = one(pick(g, 0, 15, 29, 30, 31, 45, 59))
	case 4:
		c.Hour = pick(g, []rng3{{0, 3, 0}}, listOf(1, 2), listOf(23, 0))
		c.Minute = listOf(0, 10, 20, 30, 40, 50)
	case 5: // any time of day, once
		c.Hour = one(g.between(0, 23))
		c.Minute = one(pick(g, 0, 15, 30, 45))
	case 6:
		c.Second = []rng3{{0, 59, 20}}
		c.Minute = full(0, 59)
		c.Hour = pick(g, full(0, 23), listOf(0, 1, 2))
	default:
		c.Hour = g.field(0, 23, 30, 20, 20, 20)
		c.Minute = g.field(0, 59, 30, 30, 10, 20)
		if g.chance(30) {
			c.DayOfWeek = g.field(0, 6, 40, 20, 20, 20)
		}
	}
	return c
}

func irregular() []testCase {
	g := newGen(2)
	var out []testCase
	blank := func(zone string) testCase {
		return testCase{Zone: zone, Calendars: []calendar{}, Intervals: [][2]int64{}, Excludes: []calendar{}}
	}
	lordHowe := changes("Australia/Lord_Howe", 2001, 2037)
	apia := changes("Pacific/Apia", 2001, 2037)
	kathmandu := changes("Asia/Kathmandu", 1985, 1986)
	fmt.Printf("Lord_Howe: %d changes, Apia: %d, Kathmandu: %d\n", len(lordHowe), len(apia), len(kathmandu))
	add := func(zone string, n int, cursor func(i int) int64) {
		for i := range n {
			c := blank(zone)
			c.After = cursor(i)
			for range pick(g, 1, 1, 1, 2) {
				c.Calendars = append(c.Calendars, g.irregularCalendar())
			}
			if g.chance(8) {
				c.Intervals = append(c.Intervals, g.interval())
			}
			if g.chance(10) {
				if e, ok := g.exclusion(&c); ok {
					c.Excludes = append(c.Excludes, e)
				}
			}
			out = append(out, c)
		}
	}
	near := func(t []int64) int64 {
		if g.chance(45) {
			return t[g.IntN(len(t))] + g.i64(-5400, 5400)
		}
		return t[g.IntN(len(t))] + g.i64(-36*3600, 36*3600)
	}
	add("Australia/Lord_Howe", 150, func(int) int64 { return near(lordHowe) })
	add("Pacific/Apia", 110, func(i int) int64 {
		if i < 60 {
			return g.i64(unix(2011, 12, 28), unix(2012, 1, 3)-1)
		}
		return near(apia)
	})
	add("Asia/Kathmandu", 60, func(i int) int64 {
		if i < 30 {
			return g.i64(unix(1985, 12, 31), unix(1986, 1, 3)-1)
		}
		return near(kathmandu)
	})
	for i := range 90 {
		c := blank("")
		for range pick(g, 1, 1, 2) {
			iv := pick[int64](g, 60, 300, 420, 3600, 5400, 86400, 172800, g.i64(60, 3*day))
			c.Intervals = append(c.Intervals, [2]int64{iv, g.i64(1, iv-1)})
		}
		c.After = g.i64(-5*day, 5*day)
		if g.chance(30) {
			c.After = g.i64(-7200, 7200)
		}
		if i >= 55 { // start before 1970
			s := g.i64(unix(1960, 1, 1), unix(1970, 1, 1)-1)
			if g.chance(40) {
				s = -g.i64(1, 10*day)
			}
			c.Start = ptr(s)
			c.After = pick(g, s+g.i64(-10*day, 10*day), g.i64(unix(1960, 1, 1), -1), g.i64(-5*day, -1))
			c.After = min(c.After, -1)
		}
		out = append(out, c)
	}
	return out
}

func write(path string, cases []testCase) {
	f, err := os.Create(path)
	if err != nil {
		panic(err)
	}
	w := bufio.NewWriter(f)
	enc := json.NewEncoder(w)
	zones := map[string]int{}
	var slowest time.Duration
	var exhausted, odd int
	for i := range cases {
		c := &cases[i]
		began := time.Now() // diagnostics only, never affects output
		c.run()
		slowest = max(slowest, time.Since(began))
		zones[c.Zone]++
		if c.Exhausted {
			exhausted++
		}
		if !slices.IsSorted(c.Times) || len(slices.Compact(slices.Clone(c.Times))) != len(c.Times) {
			odd++
		}
		if err := enc.Encode(c); err != nil {
			panic(err)
		}
	}
	if err := w.Flush(); err != nil {
		panic(err)
	}
	if err := f.Close(); err != nil {
		panic(err)
	}
	fmt.Printf("%s: %d cases, per zone %v, exhausted %d, non-increasing %d, slowest case %v\n",
		path, len(cases), zones, exhausted, odd, slowest.Round(time.Millisecond))
}

func main() {
	// time/tzdata is only a fallback in Go; ZONEINFO takes priority over the
	// host's files, so point it at the toolchain's own copy.
	root := runtime.GOROOT()
	zip := filepath.Join(root, "lib", "time", "zoneinfo.zip")
	if _, err := os.Stat(zip); err != nil {
		panic(err)
	}
	os.Setenv("ZONEINFO", zip)
	version := "unknown"
	if b, err := os.ReadFile(filepath.Join(root, "lib", "time", "update.bash")); err == nil {
		if m := regexp.MustCompile(`(?m)^CODE=(\S+)`).FindSubmatch(b); m != nil {
			version = string(m[1])
		}
	}
	fmt.Printf("%s, tzdata %s\n", runtime.Version(), version)
	write("../../results/temporal-server-1.33.0.jsonl", regular())
	write("../../results/temporal-server-1.33.0-irregular.jsonl", irregular())
	writeCron("../../results/temporal-server-1.33.0-cron.jsonl", cronCases())
	writeText("../../results/temporal-server-1.33.0-cron-text.jsonl", textCases())
}
