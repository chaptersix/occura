import itertools
import random
import signal
import statistics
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


def lists(result):
    """Every column of a result, and `resume`."""
    names = [n for n in dir(result) if not n.startswith("_") and n != "best"]
    out = {name: getattr(result, name) for name in names}
    if hasattr(result, "best"):
        out["best"] = list(zip(result.best.row, result.best.unix, strict=True))
    resume = out.pop("resume")
    return {k: v if k == "best" else v.tolist() for k, v in out.items()}, resume


class Parts(unittest.TestCase):
    """Calls with a limit, over parts of the rows, and the reductions."""

    count = 40_000
    groups = 700

    @classmethod
    def setUpClass(cls):
        # More rows than two blocks of one thread, with many equal instants.
        rows = population(cls.count, seed=65)
        columnar = occura.Rows(*columns(rows))
        cls.sources = [columnar, columnar.open()]
        cls.group = [i * 31 % (cls.groups - 1) for i in range(cls.count)]

    def calls(self, source):
        """Each call as a function of the rows, the last result and options."""
        group = self.group
        yield lambda rows, last, **o: source.next(AFTER, rows=rows, **o)
        yield lambda rows, last, **o: source.earliest(
            AFTER, 300, best=last and last.best, rows=rows, **o
        )
        yield lambda rows, last, **o: source.least(
            AFTER,
            array("q", group[rows.start : rows.stop]),
            self.groups,
            best=last and last.best,
            rows=rows,
            **o,
        )
        yield lambda rows, last, **o: source.due(AFTER, AFTER + DAY, 3, rows=rows, **o)

    def test_threads_and_sources_agree(self):
        every = range(self.count)
        for calls in zip(*(self.calls(source) for source in self.sources), strict=True):
            want = lists(calls[0](every, None))
            self.assertIsNone(want[1])
            for call in calls:
                for threads in (1, 2, 4):
                    self.assertEqual(lists(call(every, None, threads=threads)), want)

    def test_the_reductions_against_sorted(self):
        """The expected results come from `next` and plain Python."""
        for source in self.sources:
            got = source.next(AFTER)
            found = [(t, i) for i, t in enumerate(got.unix) if got.status[i] == 0]
            self.assertLess(len(set(t for t, _ in found)), len(found) / 2)
            for most in (0, 1, 300, len(found), len(found) + 9, 2**62):
                best = source.earliest(AFTER, most, threads=3).best
                want = sorted(found)[:most]
                self.assertEqual(list(zip(best.unix, best.row, strict=True)), want)
                self.assertEqual(len(best), len(want))
            least = {}
            for entry in sorted(found, reverse=True):
                least[self.group[entry[1]]] = entry
            want = [least.get(g, (0, -1)) for g in range(self.groups)]
            self.assertEqual(want[-1], (0, -1))
            best = source.least(AFTER, self.group, self.groups, threads=3).best
            self.assertEqual(list(zip(best.unix, best.row, strict=True)), want)

    def continued(self, call, first, options):
        """Call until the end and join the parts."""
        joined, last, parts = {}, None, 0
        while first is not None:
            last = call(range(first, self.count), last, **options)
            columns, resume = lists(last)
            done = (self.count if resume is None else resume) - first
            for name in ("status", "reason"):
                self.assertEqual(len(columns[name]), self.count - first)
            rest = columns["status"][done:]
            self.assertEqual(rest, [12] * len(rest))
            for name in ("reason", "more", "unix"):
                if name in columns and not (name == "unix" and "row" in columns):
                    self.assertFalse(any(columns[name][done:]), name)
                    columns[name] = columns[name][:done]
            columns["status"] = columns["status"][:done]
            for name, values in columns.items():
                joined[name] = values if name == "best" else joined.get(name, []) + values
            first, parts = resume, parts + 1
        return joined, parts

    def test_parts_equal_the_whole(self):
        # The limit of rows in a call: below, at and beyond a block.
        limits = [{"call_effort": n * 100_000 + 7} for n in (3_001, 16_384, 25_000)]
        for source in self.sources:
            for call in self.calls(source):
                want, _ = lists(call(range(self.count), None))
                for limit in limits:
                    for threads in (1, 3):
                        got, parts = self.continued(call, 0, {**limit, "threads": threads})
                        rows = limit["call_effort"] // 100_000
                        self.assertEqual(parts, -(-self.count // rows))
                        self.assertEqual(got, want)

    def test_pairs_that_do_not_fit(self):
        for source in self.sources:
            whole = source.due(AFTER, AFTER + DAY, 3)
            want, _ = lists(whole)
            rows = want["row"]
            # Small limits take many calls, which makes the test slow.
            cases = [(3, 60), (500, 5_000)]
            cases += [(n, self.count) for n in (9_001, len(rows) - 1, len(rows))]
            for most, asked in cases:
                first = self.count - asked
                extent = range(first, self.count)
                for threads in (1, 3):
                    call = lambda r, _, **o: source.due(AFTER, AFTER + DAY, 3, rows=r, **o)
                    options = {"max_pairs": most, "threads": threads}
                    got, _ = self.continued(call, first, options)
                    at = [i for i, row in enumerate(rows) if row in extent]
                    self.assertEqual(got["row"], [rows[i] for i in at])
                    self.assertEqual(got["unix"], [want["unix"][i] for i in at])
                    for name in ("status", "reason", "more"):
                        self.assertEqual(got[name], want[name][first:])
                    # One call stops at the first row that does not fit.
                    one = source.due(AFTER, AFTER + DAY, 3, rows=extent, **options)
                    self.assertLessEqual(len(one.row), most)
                    if one.resume is not None:
                        size = rows.count(one.resume)
                        self.assertGreater(len(one.row) + size, most)

    def test_many_pairs(self):
        """Limits around the pairs that the binding asks for at a time."""
        texts = ["* * * * *", "0 9 * * *", "bad", "*/2 * * * *", "0 0 30 2 *"]
        rows = occura.Rows("cron-vixie", texts * 90)
        for source, most in itertools.product((rows, rows.open()), (1_440, 65_536)):
            want, resume = lists(source.due(0, DAY, most))
            counts = [1_440, 1, 0, 720, 0] * 90
            total = sum(counts)
            self.assertEqual((len(want["row"]), resume), (total, None))
            for limit in (65_536, 65_537, 131_074, total - 1, total):
                ends = list(itertools.accumulate(counts))
                done = sum(end <= limit for end in ends)
                for threads in (1, 3):
                    got = source.due(0, DAY, most, max_pairs=limit, threads=threads)
                    self.assertEqual(got.resume, done if done < len(rows) else None)
                    for name in ("row", "unix"):
                        self.assertEqual(getattr(got, name).tolist(), want[name][: ends[done - 1]])
                    rest = [12] * (len(rows) - done)
                    self.assertEqual(got.status.tolist(), want["status"][:done] + rest)

    def cost(self, call, other):
        """The CPU time of a call over that of the other. The speed of a busy
        machine can change twofold, so this is the median of the ratios of runs
        in pairs. The clock of Windows has steps of 16 ms."""

        def seconds(call):
            start, runs = time.process_time(), 0
            while (spent := time.process_time() - start) < 0.1:
                call()
                runs += 1
            return spent / runs

        return statistics.median(seconds(call) / seconds(other) for _ in range(9))

    def test_a_call_does_no_more_than_its_limits_allow(self):
        # Distinct rows, since equal ones are evaluated once.
        text = [f"*/{i + 1} * * * *" for i in range(20)] * 2
        batch = occura.Rows("cron-vixie", text, zone=["UTC"] * 20 + [None] * 20).open()
        some = self.cost(
            lambda: batch.due(0, 400 * DAY, 2_000, max_pairs=2_000),
            lambda: batch.due(0, 400 * DAY, 2_000),
        )
        self.assertLess(some, 1 / 4)
        # No row is evaluated twice in one call. The host writes at most
        # 4 * 65,537 pairs at a time, which four of the dense rows fill, so the
        # costly row with its 67 pairs has to wait for the next time.
        start = "DTSTART:20270813T000000Z\nRRULE:FREQ=MINUTELY"
        costly = start + ";BYDAY=FR;BYMONTHDAY=13;BYHOUR=0;BYMINUTE=0"
        batch = occura.Rows("rrule-fragment", [start] * 4 + [costly]).open()
        window = (AFTER, AFTER + 40 * 365 * DAY, 65_536)
        together = self.cost(
            lambda: batch.due(*window, effort=2**32 - 1, rows=range(5)),
            lambda: batch.due(*window, effort=2**32 - 1, rows=range(4, 5)),
        )
        # About 1.1 times, and 2.1 if the costly row is evaluated twice.
        self.assertLess(together, 1.5)

    def test_call_effort(self):
        rows = occura.Rows("cron-vixie", ["* * * * *"] * 5)
        for source in (rows, rows.open()):
            for call, attempted in ((0, 0), (9, 0), (10, 1), (39, 3), (50, 5), (2**64 - 1, 5)):
                got = source.next(AFTER, effort=10, call_effort=call)
                ends = [status != 12 for status in got.status]
                self.assertEqual(ends, [i < attempted for i in range(5)])
                self.assertEqual(got.resume, attempted if attempted < 5 else None)
            # With an effort of 0 the limit of the call has no effect.
            got = source.next(AFTER, effort=0, call_effort=0)
            self.assertEqual((got.status.tolist(), got.resume), ([8] * 5, None))
            got = source.next(AFTER, call_effort=200_000, rows=range(2, 5))
            self.assertEqual((got.status.tolist(), got.resume), ([0, 0, 12], 4))
            for call in (-1, 2**64):
                with self.assertRaises(OverflowError):
                    source.next(AFTER, call_effort=call)

    def test_ranges(self):
        rows = occura.Rows("cron-vixie", ["* * * * *"] * 5)
        for source in (rows, rows.open()):
            self.assertEqual(source.next([1, 61], rows=range(3, 5)).unix.tolist(), [60, 120])
            self.assertEqual(source.due(0, 60, 1, rows=range(3, 5)).row.tolist(), [3, 4])
            for empty in (range(0), range(5, 5)):
                got = source.earliest([], 3, rows=empty)
                self.assertEqual((len(got), len(got.best), got.resume), (0, 0, None))
            bad = (range(6), range(-1, 3), range(3, 1), range(0, 4, 2), range(4, 0, -1))
            for wrong in bad + (range(2**70, 2**70), range(2**127, 2**127)):
                with self.assertRaisesRegex(ValueError, "within the 5 rows"):
                    source.next(AFTER, rows=wrong)
            for wrong in (3, slice(0, 3), [0, 1]):
                with self.assertRaisesRegex(TypeError, "rows is not a range"):
                    source.next(AFTER, rows=wrong)
            with self.assertRaisesRegex(ValueError, "after has more than 2 rows"):
                source.next([AFTER] * 5, rows=range(2))

    def test_arguments_of_the_reductions(self):
        rows = occura.Rows("cron-vixie", ["* * * * *"] * 3)
        for source in (rows, rows.open()):
            forms = [[0, 1, 0], array("q", [0, 1, 0]), numpy.array([0, 1, 0], "i1")]
            for group in forms + [numpy.array([0, 1, 0]), iter([0, 1, 0])]:
                best = source.least(AFTER, group, 3).best
                self.assertEqual(best.row.tolist(), [0, 1, -1])
            for wrong in ([0, 3, 0], [0, -1, 0], array("q", [0, 3, 0]), [0, 1], [0] * 4):
                with self.assertRaisesRegex(ValueError, "group"):
                    source.least(AFTER, wrong, 3)
            with self.assertRaisesRegex(ValueError, "group in row 1 is 18446744073709551616"):
                source.least(AFTER, [0, 2**64, 0], 3)
            with self.assertRaises(TypeError):
                source.least(AFTER, [0, 1.0, 0], 3)
            raw = bytes(3)
            for wrong in (raw, bytearray(raw), memoryview(raw)):
                with self.assertRaisesRegex(TypeError, "group is a buffer of single bytes"):
                    source.least(AFTER, wrong, 3)
            earliest, least = source.earliest(AFTER, 3).best, source.least(AFTER, [0] * 3, 3).best
            with self.assertRaisesRegex(ValueError, "the other one"):
                source.earliest(AFTER, 3, best=least)
            with self.assertRaisesRegex(ValueError, "the other one"):
                source.least(AFTER, [0] * 3, 3, best=earliest)
            with self.assertRaisesRegex(ValueError, "best has 3 entries and most is 2"):
                source.earliest(AFTER, 2, best=earliest)
            with self.assertRaisesRegex(ValueError, "best has 3 groups and groups is 2"):
                source.least(AFTER, [0] * 3, 2, best=least)
            with self.assertRaisesRegex(ValueError, "max_pairs is less than max_items"):
                source.due(0, 60, 5, max_pairs=4)
            with self.assertRaises(MemoryError):
                source.least(AFTER, [0] * 3, 2**59)

    def test_best_does_not_change(self):
        rows = occura.Rows("cron-vixie", ["0 * * * *", "* * * * *"])
        first = rows.earliest(AFTER, 1, rows=range(1)).best
        second = rows.earliest(AFTER, 1, rows=range(1, 2), best=first).best
        self.assertEqual((first.row.tolist(), second.row.tolist()), ([0], [1]))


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
        with self.assertRaisesRegex(ValueError, "zone has 2 rows, not 3"):
            occura.Rows("cron-vixie", self.text, zone=["UTC"] * 2)
        rows = occura.Rows("cron-vixie", self.text)
        for after in ([1], array("q", [1])):
            with self.assertRaisesRegex(ValueError, "after has 1 rows, not 3"):
                rows.next(after)
        with self.assertRaisesRegex(ValueError, "threads is 0"):
            rows.next(AFTER, threads=0)

    def test_endless_iterables(self):
        with self.assertRaisesRegex(ValueError, "zone has more than 3 rows"):
            occura.Rows("cron-vixie", self.text, zone=itertools.repeat("UTC"))
        with self.assertRaisesRegex(ValueError, "after has more than 3 rows"):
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
            # One block of rows that all use up their effort, which takes more
            # than a minute. The host gets 4 of them at a time.
            batch = occura.Rows("cron-vixie", ["* * * * *", "*/1 * * * *"] * 8_000).open()
            for threads in (1, 2):
                begin = time.perf_counter()
                signal.setitimer(signal.ITIMER_REAL, 0.05)
                with self.assertRaises(Stop):
                    batch.due(0, 40 * DAY, 60_000, threads=threads)
                self.assertLess(time.perf_counter() - begin, 5)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, old)


if __name__ == "__main__":
    unittest.main()
