# Notices of the vendored calendar files

The files under `vendored/` come from the sources below, at the commit named.
`vendored.json` selects them and `mise run vendor` writes them.
In the column Change, *extracted* means that the calendar was taken out of a
file of code and written with CRLF line ends. *Template filled* means that
the `$name:` variables of a CalDAVTester template were filled, its dates
relative to 2026-06-15. *Replaced* names the kinds of things that the
rules of `design/vendor.rs` replaced. An empty cell means that the file is
as in its source.

## caldavtester

Source: <https://github.com/apple/ccs-caldavtester>, commit `bed21e5924275552c1561febc8203a9f194cf737`. Licence: Apache-2.0, stated in `LICENSE.txt`.

Copyright (c) 2006-2016 Apple Inc. All rights reserved.

| File under `vendored/` | In the source | Change |
|---|---|---|
| `caldavtester/alarm-dismissal-5.ics` | `Resource/CalDAV/alarm-dismissal/5.ics` | template filled |
| `caldavtester/availability-2.ics` | `Resource/CalDAV/availability/2.ics` | template filled; replaced addresses, texts |
| `caldavtester/availability-4.ics` | `Resource/CalDAV/availability/4.ics` | template filled; replaced texts |
| `caldavtester/bulk-simple-4.ics` | `Resource/CalDAV/bulk/simple/4.ics` | template filled |
| `caldavtester/default-alarms-put-5.ics` | `Resource/CalDAV/default-alarms/put/5.ics` | template filled |
| `caldavtester/dropbox-2.ics` | `Resource/CalDAV/dropbox/2.ics` | template filled; replaced URLs, X- values, addresses, names |
| `caldavtester/errors-2.ics` | `Resource/CalDAV/errors/2.ics` | template filled |
| `caldavtester/errors-3.ics` | `Resource/CalDAV/errors/3.ics` | template filled |
| `caldavtester/errors-33.ics` | `Resource/CalDAV/errors/33.ics` | template filled; replaced texts |
| `caldavtester/errors-35.ics` | `Resource/CalDAV/errors/35.ics` | template filled; replaced addresses, names |
| `caldavtester/errors-40.ics` | `Resource/CalDAV/errors/40.ics` | template filled; replaced texts |
| `caldavtester/errors-44.ics` | `Resource/CalDAV/errors/44.ics` | template filled |
| `caldavtester/errors-45.ics` | `Resource/CalDAV/errors/45.ics` | template filled |
| `caldavtester/errors-47.ics` | `Resource/CalDAV/errors/47.ics` | template filled |
| `caldavtester/errors-48.ics` | `Resource/CalDAV/errors/48.ics` | template filled |
| `caldavtester/errors-49.ics` | `Resource/CalDAV/errors/49.ics` | template filled |
| `caldavtester/errors-7.ics` | `Resource/CalDAV/errors/7.ics` | template filled |
| `caldavtester/errors-8.ics` | `Resource/CalDAV/errors/8.ics` | template filled |
| `caldavtester/extended-freebusy-14.ics` | `Resource/CalDAV/extended-freebusy/14.ics` | template filled; replaced addresses |
| `caldavtester/floating-7.ics` | `Resource/CalDAV/floating/7.ics` | template filled |
| `caldavtester/floating-put-7.ics` | `Resource/CalDAV/floating/put/7.txt` | template filled; replaced host names |
| `caldavtester/implicit-auto1-suite7-1.ics` | `Resource/CalDAV/implicit/auto1/suite7/1.ics` | template filled; replaced addresses, names, texts |
| `caldavtester/implicit-auto3-suite3-1.ics` | `Resource/CalDAV/implicit/auto3/suite3/1.ics` | template filled; replaced addresses, names |
| `caldavtester/implicit-automodes-data-1.ics` | `Resource/CalDAV/implicit/automodes/data/1.ics` | template filled; replaced texts |
| `caldavtester/implicit-groups-splitemptyadd-5.ics` | `Resource/CalDAV/implicit/groups/splitemptyadd/5.ics` | template filled; replaced addresses, names |
| `caldavtester/implicit-recur1-rrule-1.ics` | `Resource/CalDAV/implicit/recur1/rrule/1.ics` | template filled; replaced addresses, names |
| `caldavtester/implicit-scenario1-no-x-properties-6.ics` | `Resource/CalDAV/implicit/scenario1/no-x-properties/6.ics` | template filled; replaced addresses, names |
| `caldavtester/implicit-scenario1-no-x-properties-8.ics` | `Resource/CalDAV/implicit/scenario1/no-x-properties/8.ics` | template filled; replaced addresses, names |
| `caldavtester/implicit-todo-missing-4.ics` | `Resource/CalDAV/implicit/todo/missing/4.ics` | template filled |
| `caldavtester/implicit-xdash-atttoorg-4.ics` | `Resource/CalDAV/implicit/xdash/atttoorg/4.ics` | template filled; replaced X- values, addresses, host names, names |
| `caldavtester/implicit-xdash-orgtoatt-4.ics` | `Resource/CalDAV/implicit/xdash/orgtoatt/4.ics` | template filled; replaced X- values, addresses, host names, names |
| `caldavtester/polls-simple-1.ics` | `Resource/CalDAV/polls/simple/1.ics` | template filled; replaced addresses, texts |
| `caldavtester/privatecomments-33.ics` | `Resource/CalDAV/privatecomments/33.ics` | template filled; replaced addresses, names |
| `caldavtester/privatecomments-38.ics` | `Resource/CalDAV/privatecomments/38.ics` | template filled; replaced X- values, addresses, names |
| `caldavtester/privateevents-48.ics` | `Resource/CalDAV/privateevents/48.ics` | template filled; replaced host names, texts |
| `caldavtester/put-12.ics` | `Resource/CalDAV/put/12.ics` | template filled; replaced addresses, names |
| `caldavtester/recurrence-splitting-attachments-1.ics` | `Resource/CalDAV/recurrence-splitting/attachments/1.ics` | template filled |
| `caldavtester/recurrence-splitting-implicit-7.ics` | `Resource/CalDAV/recurrence-splitting/implicit/7.ics` | template filled; replaced addresses, names |
| `caldavtester/recurrence-splitting-simple-5.ics` | `Resource/CalDAV/recurrence-splitting/simple/5.ics` | template filled |
| `caldavtester/recurrence-splitting-unscheduled-scheduled-1.ics` | `Resource/CalDAV/recurrence-splitting/unscheduled-scheduled/1.ics` | template filled |
| `caldavtester/recurrence-splitting-unscheduled-scheduled-2.ics` | `Resource/CalDAV/recurrence-splitting/unscheduled-scheduled/2.ics` | template filled |
| `caldavtester/recurrence-splitting-unscheduled-scheduled-6.ics` | `Resource/CalDAV/recurrence-splitting/unscheduled-scheduled/6.ics` | template filled; replaced addresses, names |
| `caldavtester/recurrenceput-1.ics` | `Resource/CalDAV/recurrenceput/1.txt` | template filled; replaced host names |
| `caldavtester/recurrenceput-17.ics` | `Resource/CalDAV/recurrenceput/17.ics` | template filled; replaced host names |
| `caldavtester/recurrenceput-2.ics` | `Resource/CalDAV/recurrenceput/2.txt` | template filled; replaced host names |
| `caldavtester/recurrenceput-22.ics` | `Resource/CalDAV/recurrenceput/22.ics` | template filled; replaced host names |
| `caldavtester/recurrenceput-6.ics` | `Resource/CalDAV/recurrenceput/6.txt` | template filled; replaced host names |
| `caldavtester/recurrenceput-8.ics` | `Resource/CalDAV/recurrenceput/8.txt` | template filled; replaced host names |
| `caldavtester/reports-put-101.ics` | `Resource/CalDAV/reports/put/101.txt` | replaced host names |
| `caldavtester/reports-put-102.ics` | `Resource/CalDAV/reports/put/102.txt` | template filled; replaced host names |
| `caldavtester/reports-put-105.ics` | `Resource/CalDAV/reports/put/105.txt` | template filled; replaced host names |
| `caldavtester/reports-put-26.ics` | `Resource/CalDAV/reports/put/26.ics` | template filled; replaced host names, texts |
| `caldavtester/reports-put-27.ics` | `Resource/CalDAV/reports/put/27.ics` | template filled; replaced host names |
| `caldavtester/rscale-bad-1.ics` | `Resource/CalDAV/rscale/bad/1.ics` | template filled |
| `caldavtester/rscale-bad-2.ics` | `Resource/CalDAV/rscale/bad/2.ics` | template filled |
| `caldavtester/rscale-chinese-monthday-2.ics` | `Resource/CalDAV/rscale/chinese/monthday/2.ics` | template filled |
| `caldavtester/rscale-chinese-monthday-3.ics` | `Resource/CalDAV/rscale/chinese/monthday/3.ics` | template filled |
| `caldavtester/rscale-chinese-monthday-4.ics` | `Resource/CalDAV/rscale/chinese/monthday/4.ics` | template filled |
| `caldavtester/rscale-chinese-monthday-5.ics` | `Resource/CalDAV/rscale/chinese/monthday/5.ics` | template filled |
| `caldavtester/rscale-chinese-monthly-2.ics` | `Resource/CalDAV/rscale/chinese/monthly/2.ics` | template filled |
| `caldavtester/rscale-chinese-monthly-3.ics` | `Resource/CalDAV/rscale/chinese/monthly/3.ics` | template filled |
| `caldavtester/rscale-chinese-monthly-4.ics` | `Resource/CalDAV/rscale/chinese/monthly/4.ics` | template filled |
| `caldavtester/rscale-chinese-monthly-5.ics` | `Resource/CalDAV/rscale/chinese/monthly/5.ics` | template filled |
| `caldavtester/rscale-ethiopic-2.ics` | `Resource/CalDAV/rscale/ethiopic/2.ics` | template filled |
| `caldavtester/rscale-gregorian-monthly-2.ics` | `Resource/CalDAV/rscale/gregorian/monthly/2.ics` | template filled |
| `caldavtester/rscale-gregorian-monthly-3.ics` | `Resource/CalDAV/rscale/gregorian/monthly/3.ics` | template filled |
| `caldavtester/rscale-gregorian-monthly-4.ics` | `Resource/CalDAV/rscale/gregorian/monthly/4.ics` | template filled |
| `caldavtester/rscale-gregorian-monthly-5.ics` | `Resource/CalDAV/rscale/gregorian/monthly/5.ics` | template filled |
| `caldavtester/rscale-gregorian-yearly-2.ics` | `Resource/CalDAV/rscale/gregorian/yearly/2.ics` | template filled |
| `caldavtester/rscale-gregorian-yearly-3.ics` | `Resource/CalDAV/rscale/gregorian/yearly/3.ics` | template filled |
| `caldavtester/rscale-gregorian-yearly-4.ics` | `Resource/CalDAV/rscale/gregorian/yearly/4.ics` | template filled |
| `caldavtester/rscale-gregorian-yearly-5.ics` | `Resource/CalDAV/rscale/gregorian/yearly/5.ics` | template filled |
| `caldavtester/schedulemaskuid-10.ics` | `Resource/CalDAV/schedulemaskuid/10.ics` | template filled; replaced addresses, names |
| `caldavtester/sharing-peruser-data-inject-1.ics` | `Resource/CalDAV/sharing/peruser-data/inject/1.ics` | template filled; replaced texts |
| `caldavtester/sharing-webcal-rolled-1.ics` | `Resource/CalDAV/sharing/webcal/rolled/1.ics` |  |
| `caldavtester/timezones-1.ics` | `Resource/CalDAV/timezones/1.ics` | template filled; replaced texts |
| `caldavtester/timezones-4.ics` | `Resource/CalDAV/timezones/4.ics` | template filled; replaced texts |
| `caldavtester/timezoneservice-GB.ics` | `Resource/CalDAV/timezoneservice/GB.ics` |  |
| `caldavtester/timezoneservice-London.ics` | `Resource/CalDAV/timezoneservice/London.ics` |  |
| `caldavtester/timezoneservice-New_York.ics` | `Resource/CalDAV/timezoneservice/New_York.ics` |  |
| `caldavtester/vtodos-1.ics` | `Resource/CalDAV/vtodos/1.ics` | template filled; replaced texts |
| `caldavtester/vtodos-4.ics` | `Resource/CalDAV/vtodos/4.ics` | template filled |
| `caldavtester/vtodos-5.ics` | `Resource/CalDAV/vtodos/5.ics` | template filled; replaced URLs |

## libical

Source: <https://github.com/libical/libical>, commit `47afbb3733dc62e5b2d824645dc7da280ec7e16c`. Licence: CC0-1.0, stated in `REUSE.toml`.

| File under `vendored/` | In the source | Change |
|---|---|---|
| `libical/America-New_York.ics` | `zoneinfo/America/New_York.ics` |  |
| `libical/America-St_Johns.ics` | `zoneinfo/America/St_Johns.ics` |  |
| `libical/America-Havana.ics` | `zoneinfo/America/Havana.ics` |  |
| `libical/America-Santiago.ics` | `zoneinfo/America/Santiago.ics` |  |
| `libical/America-Asuncion.ics` | `zoneinfo/America/Asuncion.ics` |  |
| `libical/America-Caracas.ics` | `zoneinfo/America/Caracas.ics` |  |
| `libical/America-Sao_Paulo.ics` | `zoneinfo/America/Sao_Paulo.ics` |  |
| `libical/America-Godthab.ics` | `zoneinfo/America/Godthab.ics` |  |
| `libical/America-Indiana-Indianapolis.ics` | `zoneinfo/America/Indiana/Indianapolis.ics` |  |
| `libical/Europe-London.ics` | `zoneinfo/Europe/London.ics` |  |
| `libical/Europe-Dublin.ics` | `zoneinfo/Europe/Dublin.ics` |  |
| `libical/Europe-Berlin.ics` | `zoneinfo/Europe/Berlin.ics` |  |
| `libical/Europe-Moscow.ics` | `zoneinfo/Europe/Moscow.ics` |  |
| `libical/Europe-Amsterdam.ics` | `zoneinfo/Europe/Amsterdam.ics` |  |
| `libical/Australia-Sydney.ics` | `zoneinfo/Australia/Sydney.ics` |  |
| `libical/Australia-Lord_Howe.ics` | `zoneinfo/Australia/Lord_Howe.ics` |  |
| `libical/Pacific-Chatham.ics` | `zoneinfo/Pacific/Chatham.ics` |  |
| `libical/Pacific-Apia.ics` | `zoneinfo/Pacific/Apia.ics` |  |
| `libical/Pacific-Kiritimati.ics` | `zoneinfo/Pacific/Kiritimati.ics` |  |
| `libical/Pacific-Kwajalein.ics` | `zoneinfo/Pacific/Kwajalein.ics` |  |
| `libical/Asia-Kolkata.ics` | `zoneinfo/Asia/Kolkata.ics` |  |
| `libical/Asia-Kathmandu.ics` | `zoneinfo/Asia/Kathmandu.ics` |  |
| `libical/Asia-Tehran.ics` | `zoneinfo/Asia/Tehran.ics` |  |
| `libical/Asia-Gaza.ics` | `zoneinfo/Asia/Gaza.ics` |  |
| `libical/Asia-Jerusalem.ics` | `zoneinfo/Asia/Jerusalem.ics` |  |
| `libical/Asia-Amman.ics` | `zoneinfo/Asia/Amman.ics` |  |
| `libical/Asia-Manila.ics` | `zoneinfo/Asia/Manila.ics` |  |
| `libical/Asia-Pyongyang.ics` | `zoneinfo/Asia/Pyongyang.ics` |  |
| `libical/Asia-Beirut.ics` | `zoneinfo/Asia/Beirut.ics` |  |
| `libical/Africa-Casablanca.ics` | `zoneinfo/Africa/Casablanca.ics` |  |
| `libical/Africa-Monrovia.ics` | `zoneinfo/Africa/Monrovia.ics` |  |
| `libical/Africa-Juba.ics` | `zoneinfo/Africa/Juba.ics` |  |
| `libical/Atlantic-Azores.ics` | `zoneinfo/Atlantic/Azores.ics` |  |
| `libical/Antarctica-Troll.ics` | `zoneinfo/Antarctica/Troll.ics` |  |

## vobject

Source: <https://github.com/sabre-io/vobject>, commit `07b55f458a4a2b4490766e666c07231d9d717bff`. Licence: BSD-3-Clause, stated in `LICENSE`.

| File under `vendored/` | In the source | Change |
|---|---|---|
| `vobject/Recur-EventIterator-BySetPosHangTest-1.ics` | `tests/VObject/Recur/EventIterator/BySetPosHangTest.php`, calendar 1, in `testExpand` | extracted |
| `vobject/Recur-EventIterator-ExpandFloatingTimesTest-1.ics` | `tests/VObject/Recur/EventIterator/ExpandFloatingTimesTest.php`, calendar 1, in `testExpand` | extracted |
| `vobject/Recur-EventIterator-ExpandFloatingTimesTest-2.ics` | `tests/VObject/Recur/EventIterator/ExpandFloatingTimesTest.php`, calendar 2, in `testExpand` | extracted |
| `vobject/Recur-EventIterator-IncorrectExpandTest-1.ics` | `tests/VObject/Recur/EventIterator/IncorrectExpandTest.php`, calendar 1, in `testExpand` | extracted |
| `vobject/Recur-EventIterator-MaxInstancesTest-1.ics` | `tests/VObject/Recur/EventIterator/MaxInstancesTest.php`, calendar 1, in `testExceedMaxRecurrences` | extracted |
| `vobject/Recur-EventIterator-MissingOverriddenTest-1.ics` | `tests/VObject/Recur/EventIterator/MissingOverriddenTest.php`, calendar 1, in `testExpand` | extracted; replaced texts |
| `vobject/Recur-EventIterator-OverrideDurationTest-1.ics` | `tests/VObject/Recur/EventIterator/OverrideDurationTest.php`, calendar 1, in `testOverrideDuration` | extracted; replaced texts |
| `vobject/Recur-EventIterator-OverrideFirstEventTest-1.ics` | `tests/VObject/Recur/EventIterator/OverrideFirstEventTest.php`, calendar 1, in `testOverrideFirstEvent` | extracted |
| `vobject/Recur-EventIterator-OverrideFirstEventTest-2.ics` | `tests/VObject/Recur/EventIterator/OverrideFirstEventTest.php`, calendar 2, in `testOverrideFirstEvent` | extracted |
| `vobject/Recur-EventIterator-OverrideFirstEventTest-3.ics` | `tests/VObject/Recur/EventIterator/OverrideFirstEventTest.php`, calendar 3, in `testRemoveFirstEvent` | extracted |
| `vobject/Recur-EventIterator-SameDateForRecurringEventsTest-1.ics` | `tests/VObject/Recur/EventIterator/SameDateForRecurringEventsTest.php`, calendar 1, in `testAllEventsArePresentInIterator` | extracted |
| `vobject/Component-VCalendarTest-8.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 8, in `expandData` | extracted |
| `vobject/Component-VCalendarTest-10.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 10, in `expandData` | extracted |
| `vobject/Component-VCalendarTest-12.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 12, in `expandData` | extracted |
| `vobject/Component-VCalendarTest-13.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 13, in `expandData` | extracted |
| `vobject/Component-VCalendarTest-16.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 16, in `testBrokenEventExpand` | extracted |
| `vobject/Component-VCalendarTest-17.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 17, in `testEventExpandYearly` | extracted |
| `vobject/Component-VCalendarTest-27.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 27, in `testGetBaseComponentNoResult` | extracted |
| `vobject/Component-VCalendarTest-33.ics` | `tests/VObject/Component/VCalendarTest.php`, calendar 33, in `testCalDAVMultiComponent` | extracted |
| `vobject/FreeBusyGeneratorTest-15.ics` | `tests/VObject/FreeBusyGeneratorTest.php`, calendar 15, in `testYearlyRecurrence` | extracted |
| `vobject/FreeBusyGeneratorTest-16.ics` | `tests/VObject/FreeBusyGeneratorTest.php`, calendar 16, in `testYearlyRecurrenceDuration` | extracted |
| `vobject/FreeBusyGeneratorTest-21.ics` | `tests/VObject/FreeBusyGeneratorTest.php`, calendar 21, in `testNoValidInstances` | extracted |
| `vobject/FreeBusyGeneratorTest-27.ics` | `tests/VObject/FreeBusyGeneratorTest.php`, calendar 27, in `testVAvailabilityOfficeHours` | extracted |
| `vobject/FreeBusyGeneratorTest-29.ics` | `tests/VObject/FreeBusyGeneratorTest.php`, calendar 29, in `testVAvailabilityOfficeHoursVacation` | extracted |
| `vobject/ITip-BrokerProcessReplyTest-6.ics` | `tests/VObject/ITip/BrokerProcessReplyTest.php`, calendar 6, in `testReplyWithTz` | extracted; replaced addresses |
| `vobject/ITip-BrokerProcessReplyTest-25.ics` | `tests/VObject/ITip/BrokerProcessReplyTest.php`, calendar 25, in `testReplyNewExceptionRecurrenceIdInDifferentTz` | extracted; replaced addresses |
| `vobject/ITip-BrokerAttendeeReplyTest-27.ics` | `tests/VObject/ITip/BrokerAttendeeReplyTest.php`, calendar 27, in `testCreateReplyByExceptionAllDay` | extracted; replaced addresses |
| `vobject/TimeZoneUtilTest-2.ics` | `tests/VObject/TimeZoneUtilTest.php`, calendar 2, in `testWhetherMicrosoftIsStillInsane` | extracted |

## calendarserver

Source: <https://github.com/apple/ccs-calendarserver>, commit `13c706b985fb728b9aab42dc0fef85aae21921c3`. Licence: Apache-2.0, stated in `LICENSE.txt`.

Copyright (c) 2005-2017 Apple Inc. All rights reserved.

| File under `vendored/` | In the source | Change |
|---|---|---|
| `calendarserver/test_icalendar-1.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 1, in `test_component_equality` | extracted |
| `calendarserver/test_icalendar-8.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 8, in `test_component_validate_and_fix` | extracted |
| `calendarserver/test_icalendar-11.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 11, in `test_component_timezone_validate` | extracted |
| `calendarserver/test_icalendar-18.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 18, in `test_organizers_by_instance` | extracted |
| `calendarserver/test_icalendar-101.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 101, in `test_expand_instances` | extracted |
| `calendarserver/test_icalendar-103.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 103, in `test_expand_instances` | extracted |
| `calendarserver/test_icalendar-105.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 105, in `test_expand_instances` | extracted |
| `calendarserver/test_icalendar-107.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 107, in `test_expand_instances` | extracted |
| `calendarserver/test_icalendar-115.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 115, in `test_expand_instances_for_expand` | extracted |
| `calendarserver/test_icalendar-119.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 119, in `test_expand_instances_for_expand` | extracted |
| `calendarserver/test_icalendar-125.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 125, in `test_expand_instances_lowerlimit` | extracted |
| `calendarserver/test_icalendar-172.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 172, in `test_recurring_unbounded` | extracted |
| `calendarserver/test_icalendar-173.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 173, in `test_recurring_unbounded` | extracted |
| `calendarserver/test_icalendar-199.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 199, in `test_truncate_recurrence` | extracted |
| `calendarserver/test_icalendar-203.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 203, in `test_truncate_recurrence` | extracted |
| `calendarserver/test_icalendar-209.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 209, in `test_valid_recurrence` | extracted |
| `calendarserver/test_icalendar-213.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 213, in `test_valid_recurrence` | extracted |
| `calendarserver/test_icalendar-219.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 219, in `test_valid_recurrence` | extracted |
| `calendarserver/test_icalendar-220.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 220, in `test_valid_recurrence_ids` | extracted |
| `calendarserver/test_icalendar-224.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 224, in `test_valid_recurrence_ids` | extracted |
| `calendarserver/test_icalendar-229.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 229, in `test_valid_recurrence_ids` | extracted |
| `calendarserver/test_icalendar-230.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 230, in `test_fix_invalid_recurrence_id` | extracted |
| `calendarserver/test_icalendar-233.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 233, in `test_mismatched_until` | extracted |
| `calendarserver/test_icalendar-238.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 238, in `test_remove_exdate` | extracted |
| `calendarserver/test_icalendar-241.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 241, in `test_remove_exdate` | extracted |
| `calendarserver/test_icalendar-251.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 251, in `test_perUserData` | extracted |
| `calendarserver/test_icalendar-309.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 309, in `test_hasInstancesAfter` | extracted |
| `calendarserver/test_icalendar-313.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 313, in `test_hasInstancesAfter` | extracted; replaced texts |
| `calendarserver/test_icalendar-317.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 317, in `test_hasInstancesAfter` | extracted; replaced texts |
| `calendarserver/test_icalendar-397.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 397, in `test_onlyFuturePastInstances` | extracted |
| `calendarserver/test_icalendar-433.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 433, in `test_adjustedTransp` | extracted |
| `calendarserver/test_icalendar-464.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 464, in `test_missingCommentDatestamp` | extracted |
| `calendarserver/test_icalendar-465.ics` | `twistedcaldav/test/test_icalendar.py`, calendar 465, in `test_maxAttachmentsPerInstance` | extracted |

## icalendar

Source: <https://github.com/collective/icalendar>, commit `6764f519c2f5b49057d867639de7031e01e106e1`. Licence: BSD-2-Clause, stated in `LICENSE.rst`.

| File under `vendored/` | In the source | Change |
|---|---|---|
| `icalendar/calendars-broken_dtstart.ics` | `src/icalendar/tests/calendars/broken_dtstart.ics` |  |
| `icalendar/calendars-broken_ical.ics` | `src/icalendar/tests/calendars/broken_ical.ics` | replaced texts |
| `icalendar/calendars-bom_calendar.ics` | `src/icalendar/tests/calendars/bom_calendar.ics` |  |
| `icalendar/calendars-empty_RDATE.ics` | `src/icalendar/tests/calendars/empty_RDATE.ics` |  |
| `icalendar/calendars-issue_1081_empty_rdate.ics` | `src/icalendar/tests/calendars/issue_1081_empty_rdate.ics` |  |
| `icalendar/calendars-issue_1081_freebusy_comma_separated.ics` | `src/icalendar/tests/calendars/issue_1081_freebusy_comma_separated.ics` |  |
| `icalendar/calendars-issue_1081_invalid_rrule_freq.ics` | `src/icalendar/tests/calendars/issue_1081_invalid_rrule_freq.ics` |  |
| `icalendar/calendars-issue_1081_invalid_start_valid_end.ics` | `src/icalendar/tests/calendars/issue_1081_invalid_start_valid_end.ics` |  |
| `icalendar/calendars-issue_1081_list_of_properties.ics` | `src/icalendar/tests/calendars/issue_1081_list_of_properties.ics` |  |
| `icalendar/calendars-issue_1231_recurrence.ics` | `src/icalendar/tests/calendars/issue_1231_recurrence.ics` |  |
| `icalendar/calendars-issue_1633_freebusy_with_dates.ics` | `src/icalendar/tests/calendars/issue_1633_freebusy_with_dates.ics` |  |
| `icalendar/calendars-issue_1633_rdate_with_dates.ics` | `src/icalendar/tests/calendars/issue_1633_rdate_with_dates.ics` |  |
| `icalendar/calendars-issue_1633_rdate_with_dates_and_tzid.ics` | `src/icalendar/tests/calendars/issue_1633_rdate_with_dates_and_tzid.ics` |  |
| `icalendar/calendars-issue_313_globally_unique_tzid.ics` | `src/icalendar/tests/calendars/issue_313_globally_unique_tzid.ics` | replaced host names, texts |
| `icalendar/calendars-issue_722_missing_VTIMEZONE_custom.ics` | `src/icalendar/tests/calendars/issue_722_missing_VTIMEZONE_custom.ics` |  |
| `icalendar/calendars-issue_722_timezone_transition_ambiguity.ics` | `src/icalendar/tests/calendars/issue_722_timezone_transition_ambiguity.ics` | replaced texts |
| `icalendar/calendars-invalid_duration.ics` | `src/icalendar/tests/calendars/invalid_duration.ics` | replaced texts |
| `icalendar/calendars-parsing_error_in_UTC_offset.ics` | `src/icalendar/tests/calendars/parsing_error_in_UTC_offset.ics` |  |
| `icalendar/calendars-timezone_rdate.ics` | `src/icalendar/tests/calendars/timezone_rdate.ics` |  |
| `icalendar/calendars-america_new_york.ics` | `src/icalendar/tests/calendars/america_new_york.ics` | replaced texts |
| `icalendar/calendars-pacific_fiji.ics` | `src/icalendar/tests/calendars/pacific_fiji.ics` | replaced URLs, texts |
| `icalendar/calendars-small_bad_calendar.ics` | `src/icalendar/tests/calendars/small_bad_calendar.ics` |  |
| `icalendar/calendars-issue_1050_forward_timezone_reference.ics` | `src/icalendar/tests/calendars/issue_1050_forward_timezone_reference.ics` | replaced texts |
| `icalendar/calendars-fuzz_testcase_0_char_in_component_name.ics` | `src/icalendar/tests/calendars/fuzz_testcase_0_char_in_component_name.ics` |  |
| `icalendar/calendars-fuzz_testcase_invalid_month.ics` | `src/icalendar/tests/calendars/fuzz_testcase_invalid_month.ics` |  |
| `icalendar/calendars-fuzz_testcase_vtimezone_lone_cr.ics` | `src/icalendar/tests/calendars/fuzz_testcase_vtimezone_lone_cr.ics` |  |
| `icalendar/events-event_with_recurrence.ics` | `src/icalendar/tests/events/event_with_recurrence.ics` | replaced texts |
| `icalendar/events-issue_156_RDATE_with_PERIOD_list.ics` | `src/icalendar/tests/events/issue_156_RDATE_with_PERIOD_list.ics` |  |
| `icalendar/events-issue_184_broken_representation_of_period.ics` | `src/icalendar/tests/events/issue_184_broken_representation_of_period.ics` |  |
| `icalendar/events-issue_464_invalid_rdate.ics` | `src/icalendar/tests/events/issue_464_invalid_rdate.ics` |  |
| `icalendar/timezones-issue_237_brazilia_standard.ics` | `src/icalendar/tests/timezones/issue_237_brazilia_standard.ics` |  |
| `icalendar/timezones-issue_55_parse_error_on_utc_offset_with_seconds.ics` | `src/icalendar/tests/timezones/issue_55_parse_error_on_utc_offset_with_seconds.ics` |  |

The text of the Apache License 2.0 is in [`LICENSE`](../../LICENSE). The
files of libical are under CC0 1.0 by its `REUSE.toml`.

## Licence of vobject

```text
Copyright (C) 2011-2016 fruux GmbH (https://fruux.com/)

All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

    * Redistributions of source code must retain the above copyright notice,
      this list of conditions and the following disclaimer.
    * Redistributions in binary form must reproduce the above copyright notice,
      this list of conditions and the following disclaimer in the documentation
      and/or other materials provided with the distribution.
    * Neither the name Sabre nor the names of its contributors
      may be used to endorse or promote products derived from this software
      without specific prior written permission.

    THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
    AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
    IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
    ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
    LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
    CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
    SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
    INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
    CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
    ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
    POSSIBILITY OF SUCH DAMAGE.
```

## Licence of icalendar

```text
Copyright (c) 2012-2013, Plone Foundation

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

 - Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

 - Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
