import doctest
import json
import threading
import unittest
from datetime import datetime, timedelta, timezone, tzinfo
from pathlib import Path

import occura

UTC = timezone.utc
NEW_YORK = "America/New_York"
CONFORMANCE = Path(__file__).parents[3] / "host" / "conformance.json"


def daily(zone=None):
    return occura.open("cron-kubernetes", "30 1 * * *", zone=zone)


class Forms(unittest.TestCase):
    """The form of an instant that goes in is the form that comes out."""

    # 2025-11-02 01:30 occurs twice in New York, at 05:30 and 06:30 UTC.
    first = datetime(2025, 11, 2, 5, 30, tzinfo=UTC)
    second = datetime(2025, 11, 2, 6, 30, tzinfo=UTC)

    def test_datetime(self):
        schedule = daily(NEW_YORK)
        found = schedule.next(self.first)
        self.assertEqual(found, self.second)
        self.assertIs(found.tzinfo, UTC)
        self.assertIs(schedule.matches(self.second), True)
        end = self.first + timedelta(days=1)
        page = schedule.between(self.first, end, 1)
        self.assertEqual((page.items, page.more), ((self.first,), self.first))
        page = schedule.resume(self.first, end, page.more, 5)
        self.assertEqual((page.items, page.more), ((self.second,), None))

    def test_seconds(self):
        self.assertEqual(daily(NEW_YORK).next(1_762_061_400), 1_762_065_000)
        page = daily(NEW_YORK).between(1_762_061_400, 1_762_065_000, 5)
        self.assertEqual((page.items, page.more), ((1_762_061_400,), None))
        self.assertEqual(repr(page), "Page(items=(1762061400,), more=None)")
        self.assertIs(occura.Page[int].__origin__, occura.Page)

    def test_previous(self):
        schedule = daily(NEW_YORK)
        found = schedule.previous(self.second)
        self.assertEqual(found, self.first)
        self.assertIs(found.tzinfo, UTC)
        self.assertEqual(schedule.previous(1_762_065_000), 1_762_061_400)
        self.assertEqual(schedule.previous(before=1_762_065_000, effort=2**32 - 1), 1_762_061_400)
        with self.assertRaises(TypeError):
            schedule.previous(1_762_065_000, 100_000)

    def test_other_zones_name_the_same_instant(self):
        class Overlap(tzinfo):
            """New York on that night. Windows has no data for zoneinfo."""

            def utcoffset(self, when):
                return timedelta(hours=-5 if when.fold else -4)

        # fold separates the two readings of 01:30.
        local = datetime(2025, 11, 2, 1, 30, tzinfo=Overlap())
        self.assertEqual(daily(NEW_YORK).next(local), self.second)
        after = daily(NEW_YORK).next(local.replace(fold=1))
        self.assertEqual(after, datetime(2025, 11, 3, 6, 30, tzinfo=UTC))
        east = datetime(2025, 11, 2, 11, tzinfo=timezone(timedelta(hours=5.5)))
        self.assertEqual(daily(NEW_YORK).next(east), self.second)

    def test_ends_of_the_calendar(self):
        schedule = occura.open("cron-kubernetes", "* * * * *")
        least = datetime(1, 1, 1, tzinfo=UTC)
        self.assertEqual(schedule.next(least), least + timedelta(minutes=1))
        self.assertIs(schedule.matches(least), True)
        last = datetime(9999, 12, 31, 23, 59, tzinfo=UTC)
        self.assertEqual(schedule.next(last - timedelta(seconds=1)), last)
        with self.assertRaises(occura.Exhausted):
            schedule.next(last)
        self.assertEqual(schedule.previous(least + timedelta(seconds=1)), least)
        with self.assertRaises(occura.Exhausted):
            schedule.previous(least)

    def test_mixed_forms(self):
        with self.assertRaises(TypeError):
            daily().between(0, self.first, 1)
        with self.assertRaises(TypeError):
            daily().resume(0, 100, self.first, 1)


class Spans(unittest.TestCase):
    """Lengths, the overlap query and `end_of`."""

    # January 5, 2025 is a Sunday. Ten hours from 22:00 end at 08:00 on Monday.
    start = datetime(2025, 1, 5, 22, tzinfo=UTC)
    end = datetime(2025, 1, 6, 8, tzinfo=UTC)
    week = timedelta(days=7)

    def weekly(self):
        return occura.open("cron-posix-2017", "0 22 * * 0", length="PT10H")

    def test_datetime(self):
        schedule = self.weekly()
        window = (self.end - timedelta(seconds=1), self.start + self.week * 2)
        first = (self.start,) * 2 + (self.end,)
        second = (self.start + self.week,) * 2 + (self.end + self.week,)
        page = schedule.overlapping(*window, 1)
        self.assertEqual((page.items, page.more), ((first,), (self.start, self.start)))
        for value in (*page.items[0], *page.more):
            self.assertIs(value.tzinfo, UTC)
        page = schedule.resume_overlapping(*window, *page.more, 5)
        self.assertEqual((page.items, page.more), ((second,), None))
        found = schedule.end_of(self.start)
        self.assertEqual(found, self.end)
        self.assertIs(found.tzinfo, UTC)
        self.assertIsNone(schedule.end_of(self.end))

    def test_seconds(self):
        schedule = self.weekly()
        item = (1_736_114_400, 1_736_114_400, 1_736_150_400)
        page = schedule.overlapping(1_736_150_399, 1_736_150_400, 10)
        self.assertEqual((page.items, page.more), ((item,), None))
        self.assertEqual(
            repr(page), "Spans(items=((1736114400, 1736114400, 1736150400),), more=None)"
        )
        self.assertEqual(schedule.end_of(1_736_114_400), 1_736_150_400)
        page = schedule.overlapping(start=item[0], end=item[2], max_items=1, effort=2**32 - 1)
        self.assertEqual(page.items, (item,))
        self.assertIs(occura.Spans[int].__origin__, occura.Spans)

    def test_without_a_length(self):
        schedule = occura.open("cron-posix-2017", "0 22 * * 0")
        self.assertEqual(schedule.end_of(1_736_114_400), 1_736_114_400)
        page = schedule.overlapping(1_736_114_401, 1_736_200_000, 10)
        self.assertEqual((page.items, page.more), ((), None))

    def test_mixed_forms(self):
        schedule = self.weekly()
        with self.assertRaises(TypeError):
            schedule.overlapping(0, self.end, 1)
        for window, cursor in (((0, 100), (self.start, 0)), ((0, 100), (0, self.start))):
            with self.assertRaises(TypeError):
                schedule.resume_overlapping(*window, *cursor, 1)
        with self.assertRaises(TypeError):
            schedule.resume_overlapping(self.start, self.end, 0, self.start, 1)

    def test_statuses(self):
        """The class of each status that a call with lengths can give."""
        file = json.loads(CONFORMANCE.read_text(encoding="utf-8"))
        seen = set()
        for case in file["spans"]:
            status = case["expect"]["status"]
            if status == 0:
                continue
            query = dict(case["query"] or {"call": "open"})
            name = query.pop("call")
            seen.add((name, status))
            kind = getattr(occura, occura.STATUS_NAMES[status].title().replace("-", ""))
            with self.subTest(case["name"]), self.assertRaises(kind) as caught:
                schedule = occura.open(**case["open"])
                getattr(schedule, name)(**query)
            self.assertEqual(caught.exception.status, status)
        calls = ("overlapping", "resume_overlapping")
        want = {(call, status) for call in calls for status in (3, 6, 7, 8, 10, 11)}
        want |= {("end_of", status) for status in (6, 8, 10, 11)}
        want |= {("open", status) for status in (3, 6)}
        self.assertEqual(seen, want)

    def test_length_of_another_type(self):
        with self.assertRaises(TypeError):
            occura.open("cron-posix-2017", "0 22 * * 0", length=36_000)

    def test_arguments_of_another_size(self):
        schedule = self.weekly()
        for wrong in (-1, 2**32):
            with self.assertRaises(OverflowError):
                schedule.overlapping(0, 1, wrong)
            with self.assertRaises(OverflowError):
                schedule.resume_overlapping(0, 1, 0, 0, wrong)
            with self.assertRaises(OverflowError):
                schedule.end_of(0, effort=wrong)
        with self.assertRaises(TypeError):
            schedule.end_of(0, 100_000)
        for value in (253_402_300_800, 2**70):
            with self.assertRaises(occura.OutOfRange):
                schedule.end_of(value)
            with self.assertRaises(occura.OutOfRange):
                schedule.overlapping(0, value, 1)
            with self.assertRaises(occura.OutOfRange):
                schedule.resume_overlapping(0, 1, value, value, 1)


class Refusals(unittest.TestCase):
    def calls(self, value):
        schedule = daily()
        rows = occura.Rows("cron-kubernetes", ["30 1 * * *"])
        aware = datetime(2025, 1, 1, tzinfo=UTC)
        yield lambda: schedule.next(value)
        yield lambda: schedule.previous(value)
        yield lambda: schedule.matches(value)
        yield lambda: schedule.between(value, aware, 1)
        yield lambda: schedule.between(aware, value, 1)
        yield lambda: schedule.resume(aware, aware, value, 1)
        yield lambda: schedule.end_of(value)
        yield lambda: schedule.overlapping(value, aware, 1)
        yield lambda: schedule.overlapping(aware, value, 1)
        yield lambda: schedule.resume_overlapping(aware, aware, value, aware, 1)
        yield lambda: schedule.resume_overlapping(aware, aware, aware, value, 1)
        for source in (rows, rows.open()):
            yield lambda: source.next(value)
            yield lambda: source.next([value])
            yield lambda: source.due(value, aware, 1)
            yield lambda: source.spans(value, aware, 1)

    def test_naive_datetime(self):
        class Silent(tzinfo):
            def utcoffset(self, _):
                return None

        for naive in (datetime(2025, 1, 1), datetime(2025, 1, 1, tzinfo=Silent())):
            for call in self.calls(naive):
                with self.assertRaisesRegex(ValueError, "naive datetime: without a UTC"):
                    call()

    def test_fraction_of_a_second(self):
        for call in self.calls(datetime(2025, 1, 1, 0, 0, 0, 1, tzinfo=UTC)):
            with self.assertRaisesRegex(ValueError, "whole seconds"):
                call()

    def test_a_subclass_with_finer_fractions(self):
        class Fine(datetime):  # As pandas.Timestamp.
            nanosecond = 500

        for call in self.calls(Fine(2025, 1, 1, tzinfo=UTC)):
            with self.assertRaisesRegex(ValueError, "whole seconds"):
                call()

    def test_other_types(self):
        for value in (1.0, "20250101T000000Z", None, datetime(2025, 1, 1).date()):
            for call in self.calls(value):
                with self.assertRaises(TypeError):
                    call()

    def test_int_of_any_size(self):
        for value in (253_402_300_800, 2**63 - 1, 2**63, -(2**70)):
            with self.assertRaises(occura.OutOfRange):
                daily().next(value)
            with self.assertRaises(occura.OutOfRange):
                daily().previous(value)

    def test_effort_of_another_size(self):
        for call in (daily().next, daily().previous):
            for effort in (-1, 2**32):
                with self.assertRaises(OverflowError):
                    call(0, effort=effort)

    def test_error_from_a_tzinfo(self):
        class Broken(tzinfo):
            def utcoffset(self, _):
                raise KeyError("mine")

        with self.assertRaises(KeyError):
            daily().next(datetime(2025, 1, 1, tzinfo=Broken()))

    def test_error_from_an_index(self):
        class Broken:
            def __index__(self):
                raise KeyError("mine")

        for call in self.calls(Broken()):
            with self.assertRaises(KeyError):
                call()


class Errors(unittest.TestCase):
    def test_codes_and_text(self):
        with self.assertRaises(occura.Invalid) as caught:
            occura.open("cron-posix-2017", "60 * * * *")
        self.assertEqual((caught.exception.status, caught.exception.reason), (3, 171))
        self.assertEqual(str(caught.exception), "invalid: value out of range")

    def test_previous_of_an_rrule(self):
        yearly = occura.open("rrule-value", "FREQ=YEARLY", start="20250101T000000Z")
        for before in (1_800_000_000, datetime(2027, 1, 15, tzinfo=UTC)):
            with self.assertRaises(occura.Unsupported) as caught:
                yearly.previous(before)
            self.assertEqual((caught.exception.status, caught.exception.reason), (4, 6))
            self.assertIn("previous occurrence of an RRULE format", str(caught.exception))

    def test_classes(self):
        for name in ("KnownEmpty", "Exhausted"):
            self.assertTrue(issubclass(getattr(occura, name), occura.NoOccurrence))
        # Every status except ok and the batch's not-attempted has a class.
        for code, name in occura.STATUS_NAMES.items():
            kind = getattr(occura, name.title().replace("-", ""), None)
            if name in ("ok", "not-attempted"):
                self.assertIsNone(kind)
            else:
                self.assertTrue(issubclass(kind, occura.OccuraError), code)

    def test_text_without_utf8(self):
        with self.assertRaises(UnicodeEncodeError):
            occura.open("cron-posix-2017", "\ud800")

    def test_versions(self):
        versions = occura.versions()
        self.assertRegex(versions.tzdb, r"^20\d\d[a-z]+$")
        self.assertEqual(versions.profiles["cron-vixie"], "cron-vixie-v1")
        self.assertEqual(versions.icalendar, "icalendar-v1")

    def test_threads_share_a_schedule(self):
        schedule = daily(NEW_YORK)
        found = []

        def ask():
            found.append([schedule.next(t * 86_400) for t in range(2_000)])

        threads = [threading.Thread(target=ask) for _ in range(4)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(found, [found[0]] * 4)

    def test_readme(self):
        path = Path(__file__).parents[1] / "README.md"
        result = doctest.testfile(str(path), module_relative=False, encoding="utf-8")
        self.assertGreater(result.attempted, 5)
        self.assertEqual(result.failed, 0)


if __name__ == "__main__":
    unittest.main()
