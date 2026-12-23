package main

import (
	"fmt"
	"strconv"
	"strings"
	"time"
)

// textCase records whether the server accepts a set of cron strings.
type textCase struct {
	Zone      string     `json:"zone"`
	Cron      []string   `json:"cron"`
	Note      string     `json:"note"`
	Error     *string    `json:"error"`
	Canonical *canonical `json:"canonical"`
	After     int64      `json:"after"`
	Times     []int64    `json:"times"`
	Exhausted bool       `json:"exhausted"`
}

// textSet collects cases, keeping the first of each (zone, cron) input.
type textSet struct {
	cases []textCase
	seen  map[string]bool
}

func (t *textSet) add(note, zone string, cron ...string) bool {
	key := fmt.Sprintf("%q %q", zone, cron)
	if t.seen[key] {
		return false
	}
	t.seen[key] = true
	t.cases = append(t.cases, textCase{Zone: zone, Cron: cron, Note: note, After: unix(2025, 1, 1)})
	return true
}

func textCases() []textCase {
	t := &textSet{seen: map[string]bool{}}
	t.hand()
	t.dayOfWeek()
	t.bounds()
	t.steps()
	t.durations(newGen(4))
	t.zones(newGen(5))
	t.mutants(newGen(6))
	return t.cases
}

func (t *textSet) hand() {
	x := strings.Repeat
	for _, s := range []string{
		// names and field counts
		"@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly",
		"@HOURLY", "@Daily", "@hourly x", "@hourly # x", " @hourly ", "@reboot", "@", "@ hourly", "@hourly @daily",
		"TZ=UTC @daily", "CRON_TZ=UTC @weekly # w", "0 0 * * * @daily", "@hourly 2025", "0 @hourly",
		"", " ", "#", "# only a comment", "*", "* *", "* * *", "* * * *", "* * * * *", "* * * * * *", "* * * * * * *",
		"* * * * * * * *", "* * * * * * * * *", "0 0 * * * 2026", "30 0 0 * * * 2026", "30 15 12 * * *", "30 15 12 * * * *",
		// whitespace
		"0\t0\t*\t*\t*", "0  0   * *    *", "0\u00a00\u3000*\u2003*\u2028*", "0\n0\r*\v*\f*", "0\u00850 * * *",
		"\u3000 0 0 * * * \u00a0", "0\u200b0 * * * *", "0\u200b 0 * * *", "\ufeff0 0 * * *", "0\u180e0 * * *", "0\x1f0 * * * *",
		"0, 1 * * * *", "0 ,1 * * * *", "1 - 5 * * * *", "* / 5 * * * *",
		// comments
		"0 0 * * *#c", "0 0 * * * #", "0 0 * * * # a # b", "0 0 * * 5#3", "0 0 * * 5#", "0 0 * * #5", "0 0 * # * *",
		"0 0 * * fri#2", "0 0 * * *#" + x("a", 200), "0 0 * * *#" + x("a", 201),
		"0 0 * * *#  " + x("a", 200) + "  ", "0 0 * * *#" + x(" ", 201) + "a", "0 0 * * *#" + x("\u00e9", 100), "0 0 * * *#" + x("\u00e9", 101),
		"@daily#" + x("a", 200), "@daily#" + x("a", 201), "TZ=UTC 0 0 * * *#" + x("a", 201),
		"@every 1h#" + x("a", 200), "@every 1h#" + x("a", 201), "@every 1h # hello", "@every 1h/5m # hello",
		"@every 1h#" + x("a", 1014), "@every 1h#" + x("a", 1015),
		"60 0 * * *#" + x("a", 201), "0 0 * * FR\u0130#" + x("a", 201),
		// numbers
		"00 00 * * *", "005 0 * * *", "0 0 01 02 03", "+5 0 * * *", "0 +5 * * *", "0 0 +5 * *", "0 0 * +5 *", "0 0 * * +5", "0 0 * * +05", "0 0 * * * +2026",
		"0 0 * * +7", "0 0 * * +1-+5", "++5 0 * * *", "+ 0 * * *", "5+ 0 * * *", "-5 0 * * *", "-0 0 * * *", "5- 0 * * *", "- 0 * * *", "1-5-7 0 * * *", "1--5 0 * * *",
		"5-5 0 * * *", "5-4 0 * * *", "0-0 0 * * *", "0x5 0 * * *", "0b1 0 * * *", "1_0 0 * * *", "1e1 0 * * *", "5.0 0 * * *", "\u0665 0 * * *", "\uff15 0 * * *",
		"00000000000000000000000000000005 0 * * *", "99999999999999999999 0 * * *", "4294967301 0 * * *",
		// items and lists
		"*/5 0 * * *", "5/5 0 * * *", "5-30/5 0 * * *", "1,2,3 0 * * *", "1,1,1 0 * * *", "3,2,1 0 * * *", "1-3,2-5 0 * * *", "*,5 0 * * *", "5,* 0 * * *", "*/20,5-7,59 0 * * *",
		"1, 0 * * *", ",1 0 * * *", "1,,2 0 * * *", ", 0 * * *", "0 0 * * mon,", "0 0 * * * 2025,", "0 0 * * * *,2026", "0 0 * * * 2026,*", "0 0 * * * */1", "0 0 * * * *-*",
		"*5 0 * * *", "** 0 * * *", "5* 0 * * *", "*-5 0 * * *", "5-* 0 * * *", "* 0 ? * *", "0 0 * * ?", "0 0 L * *", "0 0 * * 5L", "0 0 15W * *", "0 0 LW * *", "H 0 * * *",
		"5; 0 * * *", "\"5\" 0 * * *", "5\\ 0 * * *", "1~5 0 * * *", "1..5 0 * * *", "!5 0 * * *",
		// steps
		"*/ 0 * * *", "/5 0 * * *", "/ 0 * * *", "*/0 0 * * *", "*/00 0 * * *", "*/-1 0 * * *", "*/-0 0 * * *", "*/+5 0 * * *", "*/+0 0 * * *", "*/05 0 * * *", "3/5/7 0 * * *", "*//5 0 * * *", "*/5/ 0 * * *",
		"*/* 0 * * *", "*/1 0 * * *", "*/59 0 * * *", "*/60 0 * * *", "*/1000 0 * * *", "59/1 0 * * *", "0/60 0 * * *", "*/1.5 0 * * *", "*/1-5 0 * * *", "*/mon 0 * * *", "0 0 * * */mon", "0 0 * */jan *",
		"0 0 * * 1/mon", "*/99999999999 0 * * *", "*/4294967296 0 * * *", "*/2147483648 0 * * *", "5/4294967297 0 * * *", "*/9223372036854775807 0 * * *", "*/9223372036854775808 0 * * *",
		// day fields
		"0 0 13 * fri", "0 0 * * 1-7", "0 0 * * 1/1", "0 0 * * 1-7/1", "0 0 * * mon-7", "0 0 13 * 1-7", "0 0 * * 1-7,0", "0 0 * * 0,1-7", "0 0 1-7 * 1", "0 0 31 2 *", "0 0 29 2 *", "0 0 31 4,6 *", "0 0 31 * mon",
		"0 0 */2 * */2", "0 0 1,15 * 7", "0 0 * * 8", "0 0 32 * *", "0 0 0 * *", "0 0 * 0 *", "0 0 * 13 *", "0 24 * * *", "60 * * * *", "60 0 0 * * * *", "0 0 * * * 1999", "0 0 * * * 2101", "0 0 * * * 2000", "0 0 * * * 2100", "0 0 * * * 25",
		// names
		"0 0 * jan *", "0 0 * JANUARY *", "0 0 * Sept *", "0 0 * septem *", "0 0 * ja *", "0 0 * januaryx *", "0 0 * ju *", "0 0 * jun-jul *", "0 0 * jan-3 *", "0 0 * 3-dec/3 *", "0 0 * dec-jan *", "0 0 * jan,mar,may *", "0 0 * nov/1 *", "0 0 * mon *",
		"0 0 * * mo", "0 0 * * MON", "0 0 * * thurs", "0 0 * * tues", "0 0 * * sunday", "0 0 * * s", "0 0 * * m", "0 0 * * mons", "0 0 * * sundays", "0 0 * * mon-fri", "0 0 * * fri-mon", "0 0 * * sat-sun", "0 0 * * sun-sat", "0 0 * * sun-7", "0 0 * * 5-sun", "0 0 * * mon-fri/2",
		"0 0 * * mon/2", "0 0 * * sun/7", "0 0 * * mon-", "0 0 * * -fri", "0 0 * * monfri", "0 0 * * mon.", "0 0 * * jan", "0 0 mon * *", "0 mon * * *", "jan 0 * * *", "0 0 * * * jan", "0 0 * * day",
		"0 0 * * fr\u0130", "0 0 * * FR\u0130", "0 0 * APR\u0130L *", "0 0 * APR\u0130 *", "0 0 * * fr\u0130-sat", "0 0 * * fr\u0131", "0 0 * * \u0130", "0 0 * * \u017fun", "0 0 * * FR\u0130DAY", "0 0 * * fri\u0307", "0 0 * * frid\u0130", "0 0 * * * \u0130",
		"60 0 * * FR\u0130", "0 0 * * FR\u0130/0", "0 0 * MAR\u212a *", "0 0 * * 5\u0307",
		// @every
		"@every", "@every ", "@every 1h", "@every  1h", "@every\t1h", "@every\u00a01h", "@every1h", "@every 1h ", "@every 1h 30m", "@every 1h30m", "@every 1h/", "@every 1h/ ", "@every 1h /5m", "@every 1h/ 5m", "@every 1h/5m", "@every 1h/5m/1m", "@every /5m", "@every /",
		"@every 1h/0", "@every 1h/0s", "@every 1h/-0s", "@every 1h/-5m", "@every 1h/+5m", "@every +1h", "@every -1h", "@every -0", "@every 0", "@every 1h/1h", "@every 1h/59m59s999999999ns", "@every 1h/2h", "@every 1", "@every h", "@every 1x", "@every 1H", "@every 1hour", "@every 1w", "@every 1M",
		"@every 1.5h", "@every .5h", "@every 1.h", "@every .h", "@every 1.5d", "@every .5d", "@every 1.d", "@every 1,5h", "@every 0.5s", "@every 1h/0.5s", "@every 1h/1.5m", "@every 0.5s/5m", "@every 1.2.3d",
		"@every 1500ms", "@every 1500ms/1200ms", "@every 2s/1500ms", "@every 90s500ms", "@every 999ms", "@every 1000ms", "@every 999999999ns", "@every 1000000000ns", "@every 1000000us", "@every 1000000\u00b5s", "@every 1000000\u03bcs", "@every 1d", "@every 1d12h", "@every 12h1d", "@every 1d1d", "@every 01d", "@every +1d", "@every 1D",
		"@every 1h1h", "@every 30m1h", "@every 1h0", "@every 0h", "@every 1s/0ns", "@every 1s/999ms", "@every 1h\u00a0", "@every 1h\u00a030m",
		"@everything 90m", "@everyone 1h/5m", "@everything", "@every/1h", "@every/1h 5m", "@everything 1.5h", "@everything 1x", "@everything 0s", "@every@every 1h", "@EVERY 1h", "@Every 1h", "@every 1h * * *", "@every 0 0 * * *", "@every #1h", "@every 1h@hourly",
		"@every 2562047h47m16s854ms775us807ns", "@every 2562047h47m16s854ms775us808ns", "@every 9223372036854775807ns", "@every 9223372036854775808ns", "@every 106751d", "@every 106752d",
		// zone prefixes
		"CRON_TZ=Europe/London @every 1h", "TZ=Nope/Zone @every 1h", "TZ=UTC @every 1h/5m", "TZ= @every 1h", "TZ=UTC @everything 1h", "TZ=UTC @every 1x", "TZ=UTC @every",
		"TZ= 0 0 * * *", "CRON_TZ= 0 0 * * *", "TZ=", "TZ=UTC", "TZ=UTC ", "TZ=UTC\t0 0 * * *", "TZ=UTC\u00a00 0 * * *", "TZ=UTC \t0 0 * * *", "TZ=UTC   0 0 * * *", " TZ=UTC 0 0 * * *", "TZ=UTC\t 0 0 * * *",
		"TZ=UTC 0 0 * * *", "CRON_TZ=UTC 0 0 * * *", "tz=UTC 0 0 * * *", "cron_tz=UTC 0 0 * * *", "Cron_TZ=UTC 0 0 * * *", "TZ =UTC 0 0 * * *", "TZ:UTC 0 0 * * *", "XTZ=UTC 0 0 * * *", "TIMEZONE=UTC 0 0 * * *",
		"TZ=Nope/Zone 0 0 * * *", "TZ=Nope/Zone 60 0 * * *", "TZ=Europe/London 0 0 * * *", "CRON_TZ=America/New_York 0 9 * * mon-fri", "TZ=Etc/UTC 0 0 * * *", "TZ=GMT 0 0 * * *", "TZ=\"UTC\" 0 0 * * *", "TZ='UTC' 0 0 * * *",
		"TZ==UTC 0 0 * * *", "TZ=UTC=x 0 0 * * *", "CRON_TZ=TZ=UTC 0 0 * * *", "TZ=UTC TZ=UTC 0 0 * * *", "TZ=UTC CRON_TZ=UTC 0 0 * * *", "0 0 * * * TZ=UTC", "# TZ=UTC 0 0 * * *", "TZ=UTC # 0 0 * * *", "TZ=UTC# 0 0 * * *", "TZ=#UTC 0 0 * * *",
		"TZ=../UTC 0 0 * * *", "TZ=/UTC 0 0 * * *", "TZ=UTC 0 0 * *", "TZ=UTC 60 0 * * *", "TZ=+05:30 0 0 * * *", "TZ=EST5EDT 0 0 * * *",
		// combined errors
		"60 24 32 13 8", "60 60 24 32 13 8 1999", "x x x x x", "*/0 */ 1/2/3 1-2-3 , ", "0 0 * * *" + x(" ", 1100), "0 0 * * " + x("1,", 600) + "1",
	} {
		t.add("hand", "", s)
	}
}

func (t *textSet) dayOfWeek() {
	add := func(item string) { t.add("dow", "", "0 0 * * "+item) }
	for a := 0; a <= 7; a++ {
		add(strconv.Itoa(a))
		for b := a; b <= 7; b++ {
			add(fmt.Sprintf("%d-%d", a, b))
			for n := 1; n <= 8; n++ {
				add(fmt.Sprintf("%d-%d/%d", a, b, n))
			}
		}
		for n := 1; n <= 8; n++ {
			add(fmt.Sprintf("%d/%d", a, n))
		}
	}
	add("*")
	for n := 1; n <= 8; n++ {
		add(fmt.Sprintf("*/%d", n))
	}
	for _, item := range []string{"sun", "mon-7", "mon-7/1", "Mon/1", "tue-7", "tue/1", "sat-7", "sat/1", "sun-7/7", "su-sa", "fri-7/2",
		"wed-7/2", "MONDAY-7/3", "mon-sat", "mon-sun", "sun-mon", "mon-7,tue", "sat,7", "7,sat", "1-7,7", "1/1,0", "mo-07", "+1-+7", "thu/3", "7-sun"} {
		add(item)
	}
}

func (t *textSet) bounds() {
	fields := []cronField{cronSecond, cronMinute, cronHour, cronDay, cronMonth, cronWeek, cronYear}
	for _, layout := range [][]int{{1, 2, 3, 4, 5}, {1, 2, 3, 4, 5, 6}, {0, 1, 2, 3, 4, 5, 6}} {
		for at, id := range layout {
			f := fields[id]
			under, lo, hi, over := f.lo-1, f.lo, f.hi, f.hi+1
			items := []string{}
			for _, v := range []int{under, lo, hi, over} {
				items = append(items, fmt.Sprint(v), fmt.Sprintf("%d/2", v))
			}
			for _, r := range [][2]int{{under, hi}, {lo, hi}, {lo, over}, {lo, lo}, {hi, hi}, {hi, over}, {hi, lo}, {over, over}} {
				items = append(items, fmt.Sprintf("%d-%d", r[0], r[1]), fmt.Sprintf("%d-%d/2", r[0], r[1]))
			}
			for _, item := range items {
				words := []string{}
				for _, other := range layout {
					if other <= 2 {
						words = append(words, "0")
					} else {
						words = append(words, "*")
					}
				}
				words[at] = item
				t.add("bounds", "", strings.Join(words, " "))
			}
		}
	}
}

func (t *textSet) steps() {
	steps := []string{"2147483646", "2147483647", "2147483648", "2147483649", "4294967294", "4294967295", "4294967296",
		"4294967297", "4294967298", "4294967299", "4294967301", "4294967311", "6442450944", "8589934592", "8589934594", "8589934599",
		"9223372036854775806", "9223372036854775807", "9223372036854775808", "18446744073709551616"}
	for _, n := range steps {
		for _, s := range []string{
			"*/%s 0 * * *", "7/%s 0 * * *", "7-40/%s 0 * * *", "0 */%s * * *", "0 5-20/%s * * *", "0 0 */%s * *", "0 0 3/%s * *",
			"0 0 * */%s *", "0 0 * feb-nov/%s *", "0 0 * * */%s", "0 0 * * 1/%s", "0 0 * * 2-7/%s", "0 0 * * 7/%s", "0 0 * * * 2020/%s", "*/%s 0 0 * * * *",
		} {
			t.add("step", "", fmt.Sprintf(s, n))
		}
	}
}

func (t *textSet) durations(g gen) {
	add := func(s string) { t.add("duration", "", s) }
	const longest = "2562047h47m16s854ms775us807ns"
	for _, d := range []string{longest, "2562047h47m16s854ms775us808ns", "-" + longest, "-2562047h47m16s854ms775us808ns", "+" + longest,
		"2562047h", "2562048h", "153722867m", "153722868m", "9223372036s", "9223372037s", "9223372036854ms", "9223372036855ms",
		"9223372036854775us", "9223372036854776us", "106750d", "106751d", "106751d23h", "106751d23h47m16s854ms775us807ns",
		"106751d23h47m16s854ms775us808ns", "106751d24h", "106752d", "106753d", "2562047h1d", "99999999d", "9007199254740993d",
		"99999999999999999999d", "99999999999999999999h", "9223372036854775807h", "9223372036854775808h", "1h9223372036854775807ns"} {
		add("@every " + d)
		add("@every " + d + "/1s")
		add("@every " + longest + "/" + d)
	}
	for _, u := range []string{"ns", "us", "\u00b5s", "\u03bcs", "ms", "s", "m", "h", "d",
		"w", "y", "M", "H", "D", "S", "MS", "Ms", "sec", "min", "hr", "days", "mo", "us\u00b5", "\u00b5", "\u039cs", "n", "u"} {
		for _, f := range []string{"@every 2%s", "@every 3000000000%s", "@every 1h/7%s", "@every 1.5%s", "@every 1h2%s", "@every -2%s"} {
			add(fmt.Sprintf(f, u))
		}
	}
	for _, ws := range []string{" ", "  ", "\t", "\u00a0", "\u3000", "\n", " \t"} {
		add("@every" + ws + "1h")
		add("@every 1h" + ws)
		add("@every 1h" + ws + "5m")
		add("@every 1h/" + ws + "5m")
		add("@every 1h" + ws + "/5m")
		add(ws + "@every 1h/5m" + ws + "# c")
	}
	for range 90 { // integer compounds that the server accepts
		add(g.every())
	}
	for range 70 { // phases around the interval
		ns := g.interval()[0] * 1e9
		if g.chance(50) {
			ns += g.i64(0, 999_999_999)
		}
		phase := ns + pick(g, -1, 0, 1, -1e9, 1e9, g.i64(-ns, ns))
		sign := ""
		if phase < 0 {
			sign, phase = "-", -phase
		}
		add("@every " + g.duration(ns) + "/" + strings.ReplaceAll(sign+g.duration(phase), "-+", "-"))
	}
	for range 30 { // around one second
		add("@every " + g.duration(1e9+pick(g, -1, 0, 1, g.i64(-999_999_999, 999_999_999))))
	}
	for range 110 { // anything near the grammar
		one := func() string {
			s := pick(g, "", "", "", "", "+", "-", "+-")
			for range pick(g, 1, 1, 2, 3) {
				s += pick(g, strconv.Itoa(g.IntN(100)), strconv.Itoa(g.IntN(5000)), fmt.Sprintf("%d.%d", g.IntN(30), g.IntN(1000)),
					fmt.Sprintf(".%d", g.IntN(100)), fmt.Sprintf("%d.", g.IntN(100)), "0", "", ".")
				s += pick(g, "h", "h", "m", "m", "s", "s", "d", "d", "ms", "us", "\u00b5s", "ns", "", "x")
			}
			return s
		}
		s := "@every " + one()
		if g.chance(35) {
			s += "/" + one()
		}
		add(s)
	}
}

func (t *textSet) zones(g gen) {
	const a, b, unknown = "America/New_York", "Europe/London", "Nope/Zone"
	strs := []string{"0 6 * * *", "TZ=" + a + " 0 7 * * *", "CRON_TZ=" + b + " 0 8 * * *", "@every 6h", "CRON_TZ=" + a + " @every 5h",
		"TZ= 0 9 * * *", "CRON_TZ=" + unknown + " 0 10 * * *"}
	names := []string{"", a, b, unknown}
	for _, x := range strs {
		for _, zone := range names {
			t.add("zone", zone, x)
			t.add("zone", zone, x, "CRON_TZ="+a+" @daily")
		}
		for _, y := range strs {
			t.add("zone", "", x, y)
			t.add("zone", pick(g, names[1:]...), x, y)
		}
	}
	for range 70 {
		t.add("zone", pick(g, names...), pick(g, strs[:6]...), pick(g, strs[:6]...), pick(g, strs[:6]...))
	}
	same := []string{"TZ=" + a + " 0 1 * * *", "CRON_TZ=" + a + " 0 2 * * *", "TZ=" + a + " @weekly # w", " CRON_TZ=" + a + "  0 3 * * *"}
	for i := range same {
		for _, zone := range names {
			t.add("zone", zone, same[i], same[(i+1)%4], same[(i+2)%4])
		}
	}
	// Names that denote one zone but differ as text.
	for _, zone := range []string{"", "UTC", "Etc/UTC", "GMT", "utc", " UTC"} {
		t.add("zone", zone, "TZ=UTC 0 0 * * *")
		t.add("zone", zone, "TZ=Etc/UTC 0 0 * * *")
		t.add("zone", zone, "TZ=UTC 0 0 * * *", "TZ=Etc/UTC 0 0 * * *")
		t.add("zone", zone, "0 0 * * *")
	}
	t.add("zone", "", "TZ=UTC 0 0 * * *", "60 0 * * *")
	t.add("zone", "", "TZ=UTC 0 0 * * *", "@every 1x")
}

const alphabet = "0123456789012345678901234567890123456789*,-/#@+.=?LW*,-/ \t\u00a0\u0130" +
	"abcdefghijlmnoprstuvyABCDEFGHIJLMNOPRSTUVY"

func (t *textSet) mutants(g gen) {
	letters := []rune(alphabet)
	letter := func() rune { return letters[g.IntN(len(letters))] }
	for n := 0; n < 1150; {
		var s string
		switch {
		case g.chance(16):
			s = g.every()
		case g.chance(8):
			s = pick(g, "TZ=", "CRON_TZ=") + pick(g, "UTC", "Europe/London") + " " + g.cronForm(2025, false)
		default:
			s = g.cronForm(2025, false)
		}
		if g.chance(8) {
			s += pick(g, " # ", "#") + "note"
		}
		r := []rune(s)
		for range pick(g, 1, 1, 2) {
			i := g.IntN(len(r))
			switch g.IntN(4) {
			case 0:
				r = append(r[:i:i], append([]rune{letter()}, r[i:]...)...)
			case 1:
				if len(r) > 1 {
					r = append(r[:i:i], r[i+1:]...)
				}
			case 2:
				r[i] = letter()
			default:
				if i+1 < len(r) {
					r[i], r[i+1] = r[i+1], r[i]
				}
			}
		}
		// Most mutants are rejected. Keep a third of those, so that enough of
		// the class says how the server read a string it accepted.
		_, err := builder.NewCompiledSpec((&testCase{}).message([]string{string(r)}))
		if err != nil && !g.chance(33) {
			continue
		}
		if t.add("mutant", "", string(r)) {
			n++
		}
	}
}

func writeText(path string, cases []textCase) {
	accepted, rejected := map[string]int{}, map[string]int{}
	var slowest time.Duration
	for i := range cases {
		c := &cases[i]
		began := time.Now() // diagnostics only, never affects output
		c.Times = []int64{}
		compiled, err := builder.NewCompiledSpec((&testCase{Zone: c.Zone}).message(c.Cron))
		if err != nil {
			text := err.Error()
			c.Error = &text
			rejected[c.Note]++
			continue
		}
		c.Canonical = canonicalOf(compiled)
		c.Times, c.Exhausted = nominal(compiled, c.After)
		accepted[c.Note]++
		slowest = max(slowest, time.Since(began))
	}
	writeLines(path, cases)
	fmt.Printf("%s: %d cases, accepted %v, rejected %v, slowest case %v\n",
		path, len(cases), accepted, rejected, slowest.Round(time.Millisecond))
}
