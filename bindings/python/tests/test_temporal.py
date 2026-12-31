import threading
import unittest
from datetime import datetime, timezone

import occura

UTC = timezone.utc


class TemporalSpec(unittest.TestCase):
    def test_calendar_and_exclusion(self):
        # Every day at 09:00 UTC but Sundays.
        daily = occura.TemporalCalendar(
            second=[(0, 0, 0)],
            minute=[(0, 0, 0)],
            hour=[(9, 0, 0)],
            day_of_month=[(1, 31, 1)],
            month=[(1, 12, 1)],
            day_of_week=[(0, 6, 1)],
        )
        sunday = occura.TemporalCalendar(
            second=[(0, 0, 0)],
            minute=[(0, 0, 0)],
            hour=[(9, 0, 0)],
            day_of_month=[(1, 31, 1)],
            month=[(1, 12, 1)],
            day_of_week=[(0, 0, 0)],
        )
        schedule = occura.open_temporal_spec(calendars=[daily], exclusions=[sunday])
        # 2027-01-02 is a Saturday.
        saturday = datetime(2027, 1, 2, 9, tzinfo=UTC)
        self.assertEqual(schedule.next(saturday), datetime(2027, 1, 4, 9, tzinfo=UTC))

    def test_intervals_bounds_and_cron_strings(self):
        schedule = occura.open_temporal_spec(intervals=[(3600, 60)], start=3660, end=7260)
        self.assertEqual(schedule.between(0, 100_000, 10).items, (3660, 7260))
        schedule = occura.open_temporal_spec(cron_strings=["0 12 * * *"])
        self.assertEqual(schedule.next(0), 43_200)

    def test_refusals(self):
        with self.assertRaises(occura.Invalid):
            occura.open_temporal_spec(intervals=[(0, 0)])
        with self.assertRaises(occura.OccuraError):
            occura.open_temporal_spec(intervals=[(60, 0)], policy="no such")
        with self.assertRaises(TypeError):
            occura.open_temporal_spec(cron_strings="0 12 * * *")
        self.assertEqual(occura.versions().temporal_spec, "temporal-calendar-v1")


class Messages(unittest.TestCase):
    def test_the_message_of_a_row_is_that_of_the_single_call(self):
        answers = occura.Rows("cron-kubernetes", ["0 25 * * *"]).next(0)
        with self.assertRaises(occura.OccuraError) as caught:
            occura.open("cron-kubernetes", "0 25 * * *")
        message = occura.status_message(answers.status[0], answers.reason[0])
        self.assertEqual(message, str(caught.exception))
        self.assertIsNone(occura.status_message(4_000, 0))


class Cancellation(unittest.TestCase):
    text = ["0 9 * * *"] * 100

    def sources(self):
        rows = occura.Rows("cron-kubernetes", self.text)
        return rows, rows.open()

    def test_a_flag_that_is_set_ends_a_call_at_its_first_row(self):
        flag = occura.Cancel()
        self.assertFalse(flag.cancelled)
        flag.cancel()
        self.assertTrue(flag.cancelled)
        for source in self.sources():
            for threads in (1, 4):
                options = dict(rows=range(3, 100), threads=threads, cancel=flag)
                for answers in (
                    source.next(0, **options),
                    source.earliest(0, 5, **options),
                    source.due(0, 86_400, 1, **options),
                    source.spans(0, 86_400, 1, **options),
                ):
                    self.assertEqual(answers.resume, 3)
                    self.assertEqual(set(answers.status.tolist()), {12})
                self.assertEqual(len(source.due(0, 86_400, 1, **options).row), 0)

    def test_a_flag_that_is_not_set_changes_nothing(self):
        for source in self.sources():
            got = source.next(0, cancel=occura.Cancel())
            self.assertIsNone(got.resume)
            self.assertEqual(got.unix.tolist(), source.next(0).unix.tolist())

    def test_a_cancelled_call_continues_to_the_same_results(self):
        # Enough rows that the flag is likely to be set while
        # the call runs. Whenever that is, the two parts make one whole.
        rows = occura.Rows("rrule-value", ["FREQ=DAILY"] * 20_000,
                           start="19000101T000000Z")
        whole = rows.next(1_800_000_000).unix.tolist()
        for threads in (1, 4):
            flag = occura.Cancel()
            timer = threading.Timer(0.005, flag.cancel)
            timer.start()
            part = rows.next(1_800_000_000, threads=threads, cancel=flag)
            timer.join()
            first = len(whole) if part.resume is None else part.resume
            self.assertEqual(part.unix.tolist()[:first], whole[:first])
            self.assertEqual(set(part.status.tolist()[first:]) - {12}, set())
            rest = rows.next(1_800_000_000, rows=range(first, len(whole)))
            self.assertEqual(rest.unix.tolist(), whole[first:])


class RowsOfACalendar(unittest.TestCase):
    file = b"""BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:a
DTSTART;TZID=America/New_York:20240603T120000
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
BEGIN:VEVENT
UID:a
RECURRENCE-ID;TZID=America/New_York:20240610T120000
DTSTART;TZID=America/New_York:20240610T150000
END:VEVENT
BEGIN:VEVENT
UID:wrong
DTSTART:20240631T090000Z
END:VEVENT
END:VCALENDAR
"""

    def test_zone_versions_and_unmatched(self):
        calendar = occura.open_calendar(self.file)
        tzdb = occura.versions().tzdb
        self.assertEqual(calendar.zone_versions(0), (("America/New_York", tzdb),))
        self.assertIsNone(calendar.zone_versions(1))
        for row in (2, -1):
            with self.assertRaises(IndexError):
                calendar.zone_versions(row)
        moved = datetime(2024, 6, 10, 16, tzinfo=UTC)
        self.assertEqual(calendar.row(0).unmatched(), (int(moved.timestamp()),))
        self.assertEqual(occura.open("cron-kubernetes", "0 9 * * *").unmatched(), ())
        self.assertEqual(calendar.next(0).status.tolist()[1], 3)


if __name__ == "__main__":
    unittest.main()
