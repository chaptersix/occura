package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"
	"slices"
	"strconv"
	"strings"
	"time"

	schedulepb "go.temporal.io/api/schedule/v1"
	"go.temporal.io/server/service/worker/scheduler"
)

// canonical is the part of CompiledSpec.CanonicalForm() that cron strings
// contribute to. Intervals are in nanoseconds.
type canonical struct {
	Zone      string     `json:"zone"`
	Calendars []calendar `json:"calendars"`
	Intervals [][2]int64 `json:"intervals"`
}

type cronCase struct {
	Zone      string     `json:"zone"`
	Cron      []string   `json:"cron"`
	Calendars []calendar `json:"calendars"`
	Intervals [][2]int64 `json:"intervals"`
	Excludes  []calendar `json:"excludes"`
	Start     *int64     `json:"start"`
	End       *int64     `json:"end"`
	After     int64      `json:"after"`
	Canonical *canonical `json:"canonical"`
	Times     []int64    `json:"times"`
	Exhausted bool       `json:"exhausted"`
}

func rawRanges(in []*schedulepb.Range) []rng3 {
	out := make([]rng3, len(in))
	for i, r := range in {
		out[i] = rng3{r.GetStart(), r.GetEnd(), r.GetStep()}
	}
	return out
}

func canonicalOf(compiled *scheduler.CompiledSpec) *canonical {
	form := compiled.CanonicalForm()
	out := &canonical{Zone: form.GetTimezoneName(), Calendars: []calendar{}, Intervals: [][2]int64{}}
	for _, c := range form.GetStructuredCalendar() {
		out.Calendars = append(out.Calendars, calendar{
			Second: rawRanges(c.Second), Minute: rawRanges(c.Minute), Hour: rawRanges(c.Hour),
			DayOfMonth: rawRanges(c.DayOfMonth), Month: rawRanges(c.Month),
			Year: rawRanges(c.Year), DayOfWeek: rawRanges(c.DayOfWeek),
		})
	}
	for _, iv := range form.GetInterval() {
		out.Intervals = append(out.Intervals, [2]int64{
			iv.GetInterval().AsDuration().Nanoseconds(), iv.GetPhase().AsDuration().Nanoseconds(),
		})
	}
	return out
}

func (c *cronCase) base() *testCase {
	return &testCase{Zone: c.Zone, Calendars: c.Calendars, Intervals: c.Intervals,
		Excludes: c.Excludes, Start: c.Start, End: c.End, After: c.After}
}

func (c *cronCase) compile() *scheduler.CompiledSpec {
	compiled, err := builder.NewCompiledSpec(c.base().message(c.Cron))
	if err != nil {
		panic(fmt.Sprintf("the server rejected a generated cron case %+q: %v", c.Cron, err))
	}
	return compiled
}

// ---- cron text generator ----

type cronField struct {
	lo, hi int
	names  []string // names[i] is the name of lo+i
	short  int      // shortest accepted prefix of a name
}

var (
	cronSecond = cronField{lo: 0, hi: 59}
	cronMinute = cronSecond
	cronHour   = cronField{lo: 0, hi: 23}
	cronDay    = cronField{lo: 1, hi: 31}
	cronMonth  = cronField{lo: 1, hi: 12, short: 3, names: []string{"january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"}}
	cronWeek   = cronField{lo: 0, hi: 7, short: 2, names: []string{"sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"}}
	cronYear   = cronField{lo: 2000, hi: 2100}
)

func (g gen) number(v int) string {
	s := strconv.Itoa(v)
	if g.chance(9) {
		s = pick(g, "0", "0", "00") + s
	}
	if g.chance(3) {
		s = "+" + s
	}
	return s
}

func (g gen) mixedCase(s string) string {
	switch g.IntN(4) {
	case 0:
		return strings.ToUpper(s)
	case 1:
		return strings.ToUpper(s[:1]) + s[1:]
	case 2:
		b := []byte(s)
		for i := range b {
			if g.chance(50) {
				b[i] -= 'a' - 'A'
			}
		}
		return string(b)
	}
	return s
}

func (g gen) cronValue(f cronField, v int) string {
	if i := v - f.lo; i < len(f.names) && g.chance(50) {
		name := f.names[i]
		n := f.short
		if g.chance(60) {
			n = g.between(f.short, len(name))
		}
		return g.mixedCase(name[:n])
	}
	return g.number(v)
}

func (g gen) cronStep(f cronField) string {
	n := pick(g, 1, 2, 2, 3, 4, 5, 7, 10, 15)
	if f.hi-f.lo < 12 {
		n = pick(g, 1, 2, 2, 3, 3, 4, 5, 6)
	}
	if g.chance(5) {
		n = f.hi - f.lo + g.between(0, 40)
	}
	return "/" + g.number(max(n, 1))
}

func (g gen) cronSpan(f cronField) string {
	a := g.between(f.lo, f.hi)
	return g.cronValue(f, a) + "-" + g.cronValue(f, g.between(a, f.hi))
}

func (g gen) cronStepped(f cronField) string {
	switch g.IntN(3) {
	case 0:
		return "*" + g.cronStep(f)
	case 1:
		return g.cronValue(f, g.between(f.lo, f.hi)) + g.cronStep(f)
	}
	return g.cronSpan(f) + g.cronStep(f)
}

func (g gen) cronList(f cronField, n int) string {
	items := make([]string, n)
	for i := range items {
		switch g.IntN(10) {
		case 0, 1:
			items[i] = g.cronSpan(f)
		case 2, 3:
			items[i] = g.cronStepped(f)
		case 4:
			items[i] = pick(g, "*", g.cronSpan(f), g.cronValue(f, f.hi))
		default:
			items[i] = g.cronValue(f, g.between(f.lo, f.hi))
		}
	}
	return strings.Join(items, ",")
}

// cronItems picks a shape; the weights are single, stepped, range, list
// (rest "*").
func (g gen) cronItems(f cronField, single, stepped, span, list int) string {
	n := g.IntN(100)
	switch {
	case n < single:
		return g.cronValue(f, g.between(f.lo, f.hi))
	case n < single+stepped:
		return g.cronStepped(f)
	case n < single+stepped+span:
		return g.cronSpan(f)
	case n < single+stepped+span+list:
		return g.cronList(f, g.between(2, 4))
	}
	return "*"
}

func (g gen) cronYears(around int) string {
	clamp := func(y int) int { return min(max(y, 2000), 2100) }
	switch g.IntN(10) {
	case 0:
		return g.number(clamp(around + g.between(0, 3)))
	case 1:
		a := clamp(around + g.between(-3, 2))
		return g.number(a) + "-" + g.number(clamp(a+g.between(0, 9)))
	case 2:
		a := clamp(around + g.between(-5, 1))
		return g.number(a) + "-" + g.number(clamp(a+g.between(2, 30))) + "/" + g.number(g.between(1, 5))
	case 3:
		return pick(g, "*", g.number(clamp(around-g.between(0, 9)))) + "/" + g.number(g.between(1, 9))
	case 4:
		return strings.Join([]string{
			g.number(clamp(around)), g.number(clamp(around + g.between(1, 3))),
			g.number(clamp(around+g.between(4, 9))) + "-" + g.number(clamp(around+g.between(9, 20))),
		}[:g.between(2, 3)], ",")
	}
	return "*"
}

// Shapes that include every weekday with a step of one, and other shapes that
// reach day of week 7.
var (
	wholeWeek = []string{"1-7", "1-7", "1/1", "1/1", "1-7/1", "1-7/1", "mon-7", "Mon-7/1", "MO/1", "01-07", "monday-7", "1-7,3", "1/01"}
	sevens    = []string{"0-7", "2-7", "5-7/2", "7", "7", "7/2", "*/7", "7/1", "7-7", "3-7/3", "1-7/2", "1-7/3", "1-7/6", "0/7", "0-7/7",
		"5-7", "fri-7", "sat-7", "sun-7", "+7", "07", "6/1", "2/1", "5/2", "tue-7/5", "7,1", "3,7", "5-7,2", "7,7", "1-6,7", "4-7/3", "0/1", "sun/7"}
)

// cronFields returns the seven fields of a string, second first.
func (g gen) cronFields(year int, near bool) [7]string {
	f := [7]string{
		g.cronItems(cronSecond, 60, 14, 10, 12),
		g.cronItems(cronMinute, 50, 18, 10, 12),
		g.cronItems(cronHour, 38, 15, 14, 13),
		"*", "*", "*",
		g.cronYears(year),
	}
	if g.chance(40) {
		f[0] = pick(g, "0", "00", "30", "*/20")
	}
	if near && g.chance(35) {
		f[2] = pick(g, "0", "1", "2", "3", "0-3", "1,2,3", "23,0,2", "1-2", "*")
	}
	both := false
	switch n := g.IntN(100); {
	case n < 20: // daily
	case n < 36: // weekly
		f[5] = g.cronItems(cronWeek, 45, 15, 25, 15)
	case n < 50: // monthly
		f[3] = g.cronItems(cronDay, 45, 20, 15, 20)
	case n < 80:
		f[3], f[5], both = g.cronItems(cronDay, 45, 20, 15, 20), g.cronItems(cronWeek, 45, 15, 25, 15), true
	case n < 88:
		f[4] = g.cronItems(cronMonth, 40, 25, 15, 20)
	default:
		f[3], f[5], both = g.cronItems(cronDay, 25, 25, 25, 25), g.cronItems(cronWeek, 25, 25, 25, 25), true
		f[4] = g.cronItems(cronMonth, 25, 25, 25, 25)
	}
	if both && g.chance(55) { // many times on each of the few days
		f[1] = pick(g, "*/10", "*/7", "0,30", "5/20", "*", "0-59/13")
		f[2] = pick(g, "*", "*/2", "0-4", "20-23", "1/5")
	}
	switch n := g.IntN(100); {
	case n < 11:
		f[5] = pick(g, wholeWeek...)
		if g.chance(75) { // daily, so that every weekday shows
			f[3], f[4] = "*", "*"
			f[1], f[2] = g.number(g.between(0, 59)), g.number(g.between(0, 23))
			f[0] = "0"
		}
	case n < 24:
		f[5] = pick(g, sevens...)
	}
	return f
}

func (g gen) space() string {
	if g.chance(90) {
		return " "
	}
	return pick(g, "  ", "\t", " \t ", "\t\t", "   ", "\u00a0", "\u3000", " \u00a0", "\u3000 ")
}

// decorate adds a comment and surrounding whitespace.
func (g gen) decorate(s string) string {
	if g.chance(15) {
		s += pick(g, " # ", "#", "\t#", " #") + pick(g, "nightly", "", "a # b", "5#3", "* * * * *", "@every 1h", "caf\u00e9 \u3000", strings.Repeat("x", 200))
	}
	if g.chance(10) {
		s = pick(g, " ", "\t", "\u00a0", "\u3000 ", "\n") + s
	}
	if g.chance(10) {
		s += pick(g, " ", "\t", "\u00a0 ", "\u3000", "\r\n")
	}
	return s
}

func (g gen) cronForm(year int, near bool) string {
	if g.chance(9) {
		return pick(g, "@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly")
	}
	f := g.cronFields(year, near)
	fields := f[:]
	switch g.IntN(6) {
	case 0, 1, 2:
		fields = f[1:6]
	case 3:
		fields = f[1:]
	}
	s := fields[0]
	for _, x := range fields[1:] {
		s += g.space() + x
	}
	return s
}

var units = []struct {
	name string
	ns   int64
}{
	{"d", 86400e9}, {"h", 3600e9}, {"m", 60e9}, {"s", 1e9}, {"ms", 1e6}, {"us", 1e3}, {"ns", 1},
}

// duration writes a number of nanoseconds as a compound of integer units.
func (g gen) duration(ns int64) string {
	var parts []string
	for _, u := range units {
		n := ns / u.ns
		last := ns%u.ns == 0
		if n == 0 && !g.chance(4) || !last && g.chance(20) || last && u.ns > 1 && g.chance(8) {
			continue
		}
		ns -= n * u.ns
		name := u.name
		if name == "us" {
			name = pick(g, "us", "\u00b5s", "\u03bcs")
		}
		digits := strconv.FormatInt(n, 10)
		if g.chance(5) {
			digits = "0" + digits
		}
		parts = append(parts, digits+name)
	}
	if len(parts) == 0 {
		return "0"
	}
	if g.chance(15) {
		g.Shuffle(len(parts), func(i, j int) { parts[i], parts[j] = parts[j], parts[i] })
	}
	s := strings.Join(parts, "")
	if g.chance(6) {
		s = "+" + s
	}
	return s
}

func (g gen) every() string {
	iv := g.interval()
	ns, phase := iv[0]*1e9, iv[1]*1e9
	switch {
	case g.chance(25):
		ns += pick(g, 500e6, 1, 999_999_999, g.i64(1, 999_999_999), 250e6, 1500)
		phase = g.i64(0, ns-1)
		if g.chance(40) { // equal to the interval once both are truncated
			phase = ns - g.i64(1, ns%1e9)
		}
	case g.chance(20):
		phase = g.i64(0, ns-1)
	}
	s := "@every " + g.duration(ns)
	switch {
	case phase != 0:
		s += "/" + g.duration(phase)
	case g.chance(30):
		s += "/"
	case g.chance(30):
		s += "/" + pick(g, "0", "0s", "+0", "-0", "0h0m")
	}
	return s
}

func cronCases() []cronCase {
	g := newGen(3)
	zones := []string{"", "America/New_York", "Europe/London", "Australia/Sydney", "Asia/Kolkata", "America/Sao_Paulo"}
	trans := map[string][]int64{}
	for _, z := range zones[1:] {
		trans[z] = changes(z, 2001, 2037)
	}
	var out []cronCase
	for i := range 2000 {
		zone := zones[i%len(zones)]
		c := cronCase{Zone: zone, Calendars: []calendar{}, Intervals: [][2]int64{}, Excludes: []calendar{}}
		near := false
		switch {
		case i < 1760:
			c.After = g.i64(unix(2001, 1, 2), unix(2037, 12, 1))
			if t := trans[zone]; len(t) > 0 && g.chance(72) {
				c.After = t[g.IntN(len(t))] + g.i64(-36*3600, 36*3600)
				if g.chance(30) {
					c.After = t[g.IntN(len(t))] + g.i64(-7200, 7200)
				}
				near = true
			}
		case i < 1880:
			c.After = g.i64(unix(2099, 1, 1), unix(2100, 12, 31))
			if g.chance(35) {
				c.After = unix(2100, 12, 31) + g.i64(-3*day, 2*day)
			}
		default:
			c.After = g.i64(floor1971, unix(2000, 1, 1)-1)
			if g.chance(25) {
				c.After = unix(2000, 1, 1) - g.i64(0, 3*day)
			}
		}
		year := time.Unix(c.After, 0).UTC().Year()

		prefixed := g.chance(22)
		for range pick(g, 1, 1, 1, 1, 2, 2, 3) {
			var s string
			switch {
			case prefixed:
				name := zone
				if name == "" {
					name = "UTC"
				}
				s = pick(g, "CRON_TZ=", "TZ=") + name + pick(g, " ", " ", " ", "  ", " \t", " \u3000") + g.cronForm(year, near)
			case g.chance(16):
				s = g.every()
			default:
				s = g.cronForm(year, near)
			}
			c.Cron = append(c.Cron, g.decorate(s))
		}
		if prefixed {
			switch {
			case g.chance(60):
				c.Zone = ""
			case zone == "":
				c.Zone = "UTC"
			}
		}
		if g.chance(18) {
			for range pick(g, 1, 1, 2) {
				c.Calendars = append(c.Calendars, g.calendar(year, near))
			}
		}
		if g.chance(12) {
			c.Intervals = append(c.Intervals, g.interval())
		}

		// The exclusion and bound helpers look at the members they must not
		// silence, so show them the server's own reading of the strings.
		seen := c.base()
		if g.chance(28) {
			form := canonicalOf(c.compile())
			seen.Calendars = form.Calendars
			seen.Intervals = [][2]int64{}
			for _, iv := range form.Intervals {
				seen.Intervals = append(seen.Intervals, [2]int64{iv[0] / 1e9, iv[1] / 1e9})
			}
			for range pick(g, 1, 1, 2) {
				if e, ok := g.exclusion(seen); ok && (len(c.Excludes) == 0 || g.compatible(seen, c.Excludes[0], e)) {
					c.Excludes = append(c.Excludes, e)
				}
			}
		}
		if g.chance(22) {
			seen.Intervals = [][2]int64{{1, 0}} // keep every start after 1971
			g.bounds(seen)
			c.Start, c.End = seen.Start, seen.End
		}
		out = append(out, c)
	}
	return out
}

// ---- output ----

func writeLines[T any](path string, cases []T) {
	f, err := os.Create(path)
	if err != nil {
		panic(err)
	}
	w := bufio.NewWriter(f)
	enc := json.NewEncoder(w)
	for i := range cases {
		if err := enc.Encode(&cases[i]); err != nil {
			panic(err)
		}
	}
	if err := w.Flush(); err != nil {
		panic(err)
	}
	if err := f.Close(); err != nil {
		panic(err)
	}
}

func writeCron(path string, cases []cronCase) {
	zones := map[string]int{}
	var short, odd int
	for i := range cases {
		c := &cases[i]
		compiled := c.compile()
		c.Canonical = canonicalOf(compiled)
		c.Times, c.Exhausted = nominal(compiled, c.After)
		zones[c.Canonical.Zone]++
		if len(c.Times) < maxTimes {
			short++
		}
		if !slices.IsSorted(c.Times) || len(slices.Compact(slices.Clone(c.Times))) != len(c.Times) {
			odd++
		}
	}
	writeLines(path, cases)
	fmt.Printf("%s: %d cases, per effective zone %v, fewer than %d times %d, non-increasing %d\n",
		path, len(cases), zones, maxTimes, short, odd)
}
