package main

import (
	"fmt"
	"github.com/teambition/rrule-go"
	"sort"
	"time"
)

func main() {
	for _, name := range []string{"UTC", "America/New_York"} {
		zone, err := time.LoadLocation(name)
		if err != nil {
			panic(err)
		}
		rule, err := rrule.NewRRule(rrule.ROption{Freq: rrule.DAILY, Dtstart: time.Date(1990, 1, 1, 9, 0, 0, 0, zone)})
		if err != nil {
			panic(err)
		}
		cursor := time.Date(2050, 1, 1, 9, 0, 0, 0, time.UTC).In(zone)
		expected := time.Date(2050, 1, 1, 9, 0, 0, 0, zone)
		if name == "UTC" {
			expected = expected.AddDate(0, 0, 1)
		}
		var samples []int
		for i := 0; i < 102; i++ {
			start := time.Now()
			hit := rule.After(cursor, false)
			elapsed := time.Since(start)
			if !hit.Equal(expected) {
				panic(hit)
			}
			if i > 0 {
				samples = append(samples, int(elapsed))
			}
		}
		sort.Ints(samples)
		fmt.Printf("rrule-go,%s,%d,%d,%d,%d\n", name, samples[50], samples[95], samples[99], samples[100])
	}
}
