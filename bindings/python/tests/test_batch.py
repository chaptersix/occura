import itertools
import random
import signal
import sys
import threading
import time
import unittest
from array import array
from datetime import datetime, timezone

import numpy
import occura

UTC = timezone.utc
# An hour before the spring change of New York in 2027.
AFTER = 1_805_004_000
DAY = 86_400


def population(count, seed=36):
    """Columns with rows that answer, end, repeat and fail."""
    pick = random.Random(seed)
    rows = []
    for _ in range(count):
        minute, hour = pick.randrange(60), pick.randrange(24)
        zone = pick.choice([None, "America/New_York", "Europe/London"])
        rows.append(
            pick.choice(
                [
                    ("cron-kubernetes", f"{minute} {hour} * * *", None, zone, None),
                    ("cron-vixie", f"*/{minute + 1} * * * *", None, zone, None),
                    ("cron-posix-2017", "30 2 * * *", None, zone, "reject"),
                    ("cron-posix-2017", f"{minute + 30} * * * *", None, None, None),
                    ("rrule-value", "FREQ=DAILY", "20240101T000000Z", None, None),
                    ("rrule-value", "FREQ=DAILY;COUNT=2", "20240101T000000Z", None, None),
                    ("rrule-value", "FREQ=DAILY", None, None, None),
                    ("cron-quartz", "0 0 12 ? * MON", None, "Nowhere", None),
                    ("cron-quartz", "ü \0", None, None, "no such"),
                    ("no such", "", None, None, None),
                ]
            )
        )
    return rows


def columns(rows):
    return [list(column) for column in zip(*rows)]


def single(row, call):
    """Status, reason and value of the single call."""
    try:
        return 0, 0, call(occura.open(*row))
    except occura.OccuraError as error:
        return error.status, error.reason, None


class Equality(unittest.TestCase):
    """A batch gives what the single call gives, row by row."""

    @classmethod
    def setUpClass(cls):
        cls.rows = population(3_000)
        columnar = occura.Rows(*columns(cls.rows))
        cls.sources = [columnar, columnar.open()]

    def test_next(self):
        # Cursors that are out of range belong to their rows alone.
        cursors = [AFTER + i * 977 for i in range(len(self.rows))]
        cursors[::50] = [2**62] * len(cursors[::50])
        want = [
            single(row, lambda schedule: schedule.next(after))
            for row, after in zip(self.rows, cursors)
        ]
        self.assertGreater(len({status for status, _, _ in want}), 5)
        for source in self.sources:
            for threads in (1, 2, 3, 100):
                got = source.next(array("q", cursors), threads=threads)
                self.assertEqual(len(got), len(self.rows))
                for i, (status, reason, unix) in enumerate(want):
                    self.assertEqual(
                        (got.status[i], got.reason[i], got.unix[i]),
                        (status, reason, unix or 0),
                        self.rows[i],
                    )

    def test_due(self):
        for max_items in (0, 1, 7, 65_536, 65_537, 2**32 - 1):
            pages = [
                single(row, lambda s: s.between(AFTER, AFTER + DAY, max_items))
                for row in self.rows
            ]
            pairs = [
                (i, unix)
                for i, (_, _, page) in enumerate(pages)
                if page
                for unix in page.items
            ]
            more = [page is not None and page.more is not None for _, _, page in pages]
            for source in self.sources:
                for threads in (1, 4):
                    got = source.due(AFTER, AFTER + DAY, max_items, threads=threads)
                    self.assertEqual(got.status.tolist(), [p[0] for p in pages])
                    self.assertEqual(got.reason.tolist(), [p[1] for p in pages])
                    self.assertEqual(got.more.tolist(), more)
                    self.assertEqual(list(zip(got.row, got.unix)), pairs)

    def test_effort(self):
        for source in self.sources:
            got = source.next(AFTER, effort=0)
            for i in range(0, len(self.rows), 7):
                status, _, _ = single(self.rows[i], lambda s: s.next(AFTER, effort=0))
                self.assertEqual(got.status[i], status)

    def test_more_rows_than_a_block_and_more_pairs_than_its_room(self):
        count = 40_000
        text = [f"{i % 60} * * * *" for i in range(count)]
        rows = occura.Rows("cron-kubernetes", text)
        for threads in (1, 4):
            got = rows.next(AFTER, threads=threads)
            # AFTER is a full hour.
            want = [AFTER + (i % 60 or 60) * 60 for i in range(count)]
            self.assertEqual(got.unix.tolist(), want)
            got = rows.due(AFTER, AFTER + 6 * 3_600, 6, threads=threads)
            want = [AFTER + i % 60 * 60 + h * 3_600 for i in range(count) for h in range(6)]
            self.assertEqual(got.unix.tolist(), want)
            self.assertEqual(got.row.tolist(), [i for i in range(count) for _ in range(6)])


class Arguments(unittest.TestCase):
    text = ["0 9 * * *", "0 10 * * *", "0 11 * * *"]

    def test_one_value_for_every_row(self):
        zones = ["Asia/Tokyo"] * 3
        one = occura.Rows("cron-vixie", self.text, zone="Asia/Tokyo").next(AFTER)
        each = occura.Rows(["cron-vixie"] * 3, iter(self.text), None, tuple(zones))
        self.assertEqual(one.unix, each.next(AFTER).unix)

    def test_cursors(self):
        rows = occura.Rows("cron-vixie", self.text)
        want = rows.next(AFTER).unix
        when = datetime.fromtimestamp(AFTER, UTC)
        forms = [
            when,
            [AFTER] * 3,
            [when, AFTER, when],
            array("q", [AFTER] * 3),
            numpy.full(3, AFTER),
            numpy.full(6, AFTER)[::2],
            numpy.full(3, AFTER, dtype=">i8"),
            numpy.full(3, AFTER, dtype="u4"),
            numpy.int64(AFTER),
            numpy.array(AFTER),
        ]
        for form in forms:
            self.assertEqual(rows.next(form).unix, want, repr(form))
        for form in (numpy.full(3, 1.5), numpy.full((3, 1), AFTER), "123", [None] * 3):
            with self.assertRaises((TypeError, ValueError)):
                rows.next(form)

    def test_bytes_are_not_cursors(self):
        rows = occura.Rows("cron-vixie", ["* * * * *"] * 8)
        raw = array("q", [AFTER]).tobytes()
        for form in (raw, bytearray(raw), memoryview(raw), numpy.zeros(8, "u1")):
            for source in (rows, rows.open()):
                with self.assertRaisesRegex(TypeError, "single bytes, not of int64"):
                    source.next(form)

    def test_strided_cursors_keep_their_order(self):
        rows = occura.Rows("cron-vixie", ["* * * * *"] * 3)
        cursors = numpy.array([0, 1, 600, 1, 1200, 1])[::2]
        self.assertEqual(rows.next(cursors).unix.tolist(), [60, 660, 1260])

    def test_shapes(self):
        with self.assertRaisesRegex(ValueError, "zone has 2 rows and text has 3"):
            occura.Rows("cron-vixie", self.text, zone=["UTC"] * 2)
        rows = occura.Rows("cron-vixie", self.text)
        for after in ([1], array("q", [1])):
            with self.assertRaisesRegex(ValueError, "after has 1 rows and text has 3"):
                rows.next(after)
        with self.assertRaisesRegex(ValueError, "threads is 0"):
            rows.next(AFTER, threads=0)

    def test_endless_iterables(self):
        with self.assertRaisesRegex(ValueError, "zone has more rows than text"):
            occura.Rows("cron-vixie", self.text, zone=itertools.repeat("UTC"))
        with self.assertRaisesRegex(ValueError, "after has more rows than text"):
            occura.Rows("cron-vixie", self.text).next(itertools.count())

    def test_text_without_utf8(self):
        with self.assertRaisesRegex(ValueError, "text in row 1 has no UTF-8 form"):
            occura.Rows("cron-vixie", ["* * * * *", "\ud800"])

    def test_types(self):
        with self.assertRaisesRegex(TypeError, "text is one str"):
            occura.Rows("cron-vixie", "0 9 * * *")
        with self.assertRaisesRegex(TypeError, "text in row 1"):
            occura.Rows("cron-vixie", ["0 9 * * *", None])
        with self.assertRaisesRegex(TypeError, "zone in row 2"):
            occura.Rows("cron-vixie", self.text, zone=[None, "UTC", float("nan")])
        for wrong in (None, [None] * 3):
            with self.assertRaisesRegex(TypeError, "format"):
                occura.Rows(wrong, self.text)

    def test_the_caller_can_change_its_lists(self):
        text = list(self.text)
        rows = occura.Rows("cron-vixie", text)
        want = rows.next(AFTER).unix
        text.clear()
        self.assertEqual(rows.next(AFTER).unix, want)

    def test_no_rows(self):
        rows = occura.Rows("cron-vixie", [])
        for source in (rows, rows.open()):
            self.assertEqual(len(source), 0)
            self.assertEqual(source.next([], threads=4).unix.tolist(), [])
            self.assertEqual(source.due(0, 1, 1, threads=4).row.tolist(), [])


class Arrays(unittest.TestCase):
    def test_columns_are_typed_buffers(self):
        rows = occura.Rows("cron-vixie", ["0 9 * * *", "bad"])
        got, due = rows.next(AFTER), rows.due(AFTER, AFTER + DAY, 5)
        kinds = [
            (got.status, "uint32"),
            (got.reason, "uint32"),
            (got.unix, "int64"),
            (due.status, "uint32"),
            (due.reason, "uint32"),
            (due.more, "bool"),
            (due.row, "int64"),
            (due.unix, "int64"),
        ]
        for column, kind in kinds:
            self.assertIsInstance(column, memoryview)
            self.assertTrue(column.readonly)
            view = numpy.asarray(column)
            self.assertEqual(view.dtype, kind)
            self.assertEqual(view.tolist(), column.tolist())
            # No copy, and the view keeps the data after the result is gone.
            self.assertFalse(view.flags.owndata)
        unix = numpy.asarray(got.unix)
        want = unix.tolist()
        del rows, got, column, view, kinds
        self.assertEqual(unix.tolist(), want)


def slow(count):
    """The text of distinct rows that take about 0.4 ms each at AFTER."""
    return [
        f"DTSTART;TZID=America/New_York:20240101T{i // 3600 % 24:02}"
        f"{i // 60 % 60:02}{i % 60:02}\nRRULE:FREQ=MINUTELY;BYDAY=MO,TU,WE,TH,FR"
        for i in range(count)
    ]


class Lock(unittest.TestCase):
    def test_other_threads_run_during_a_call(self):
        rows = occura.Rows("rrule-fragment", slow(1_000), zone="America/New_York")
        many = occura.Rows("rrule-fragment", slow(86_400) * 3, zone="America/New_York")
        kept = rows.open()
        calls = [lambda: rows.next(AFTER), lambda: kept.next(AFTER), many.open]
        for work in calls:
            times = []

            def call():
                times.append(time.perf_counter())
                work()
                times.append(time.perf_counter())

            thread = threading.Thread(target=call)
            ticks = []
            thread.start()
            while thread.is_alive():
                ticks.append(time.perf_counter())
                time.sleep(0.001)
            thread.join()
            begin, end = times
            margin = (end - begin) / 10
            within = [t for t in ticks if begin + margin < t < end - margin]
            self.assertGreater(len(within), 3, f"a call of {end - begin:.3f} s")

    @unittest.skipIf(sys.platform == "win32", "raise_signal cannot interrupt a call there")
    def test_a_signal_ends_a_call(self):
        class Stop(Exception):
            pass

        def handler(*_):
            raise Stop

        old = signal.signal(signal.SIGALRM, handler)
        try:
            # A column of unknown length is read until a signal.
            signal.setitimer(signal.ITIMER_REAL, 0.05)
            with self.assertRaises(Stop):
                occura.Rows("cron-vixie", itertools.repeat("* * * * *"))
            # 40 blocks of 16,384 rows that take about 0.4 s each.
            text = [t for slowest in slow(1_024) for t in [slowest] + [""] * 15] * 40
            rows = occura.Rows("rrule-fragment", text, zone="America/New_York")
            for threads in (1, 2):
                begin = time.perf_counter()
                signal.setitimer(signal.ITIMER_REAL, 0.05)
                with self.assertRaises(Stop):
                    rows.next(AFTER, threads=threads)
                self.assertLess(time.perf_counter() - begin, 5)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, old)


if __name__ == "__main__":
    unittest.main()
