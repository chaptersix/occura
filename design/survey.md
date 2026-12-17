# Interface survey

Source review, not a conformance or performance comparison. Links to upstream
branches may change. The APIs below informed the [proposal](README.md).

| Implementation | What a caller does | Consequence for Occura |
|---|---|---|
| [python-dateutil](https://github.com/dateutil/dateutil/blob/master/src/dateutil/rrule.py) | `rrulestr` or `rrule(freq, dtstart=…)`, then `after(dt, inc=False)`, `between`, or lazy `xafter`. `rruleset` combines dates and rules. Omitted start can use now. | Support typed and textual inputs. Require an explicit anchor. |
| [rrule.js](https://github.com/jkbrzt/rrule/blob/master/src/rrule.ts) and [RRuleSet](https://github.com/jkbrzt/rrule/blob/master/src/rruleset.ts) | `RRule.fromString`, `after`, `before`, `between`, `all(iterator)`. Separate inclusion and exclusion methods. | Avoid unbounded collection. Prefer named boundaries to a boolean controlling both endpoints. |
| [rrule-go](https://github.com/teambition/rrule-go/blob/master/rrule.go) and [Set](https://github.com/teambition/rrule-go/blob/master/rruleset.go) | `NewRRule(ROption)`, `After(t, inc)`, `Between`, or `Iterator()`. After uses zero time on no hit. | Preserve zero as a real timestamp. Carry a status through bindings. |
| [rust-rrule](https://github.com/fmeringdal/rust-rrule/blob/main/rrule/src/core/rruleset.rs) | `RRuleSet::new(start).rrule(rule).after(a).before(b).all(limit)` returns dates and a limited flag. | Distinguish output limit, search budget and actual exhaustion. |
| [libical](https://github.com/libical/libical/blob/master/src/libical/icalrecur.h) | `icalrecur_iterator_new(rule,start)`, `next`, `free`. The header restricts repositioning with COUNT. | Query cursors must not reset the rule's count. |
| [ical4j](https://github.com/ical4j/ical4j/blob/develop/src/main/java/net/fortuna/ical4j/model/Recur.java) | `getNextDate(seed,startDate)` and `getDates(seed,periodStart,periodEnd,maxCount)`. | Keep seed separate from query position. |
| [robfig/cron](https://github.com/robfig/cron/blob/master/parser.go) and [SpecSchedule](https://github.com/robfig/cron/blob/master/spec.go) | Parser options select fields. `Next(t)` uses a five-year search guard. | A finite guard alone cannot prove absence. |
| [Quartz](https://github.com/quartz-scheduler/quartz/blob/main/quartz/src/main/java/org/quartz/CronExpression.java) | `CronExpression`, `isSatisfiedBy(date)`, `getNextValidTimeAfter(date)`. | Membership is useful independently of enumeration. |
| [Temporal ScheduleSpec v1.64.6](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec) | Protobuf data for calendars, intervals, exclusions, bounds and zone data. Describe may return compiled fields. | Preserve submission separately. Distinguish nominal schedule from workflow execution. |
| [QuantLib](https://github.com/lballabio/QuantLib/blob/master/ql/time/calendar.hpp) | `isBusinessDay`, `adjust`, `advance` operate on dates. | Adjusting a date and moving by N business days have different semantics. |
| [OpenGamma Strata](https://github.com/OpenGamma/Strata/blob/main/modules/basics/src/main/java/com/opengamma/strata/basics/date/HolidayCalendar.java) | `nextOrSame`, `shift`, `combinedWith`. | Business calendar composition needs an explicit definition of which days are open. |

The recurring pattern is a typed rule plus a seed, a set layer, and an
ordered query surface. Reverse lookup appears frequently enough to reserve
`previous(before)` for future work. An unrestricted `all()` is unsafe for
unbounded rules. A convenience iterator can wrap bounded pages later.
