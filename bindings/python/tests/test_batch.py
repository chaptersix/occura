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


def difference(got, want):
    """The first difference of two long results, or None. `assertEqual` takes
    minutes to describe that of 240,000 elements."""
    if got == want:
        return None
    if type(got) is not type(want) or not isinstance(got, (list, tuple, dict)):
        return f"{got!r:.200} is not {want!r:.200}"
    if isinstance(got, dict):
        if got.keys() != want.keys():
            return f"has {list(got)}, not {list(want)}"
        pairs = [(name, got[name], want[name]) for name in got]
    else:
        pairs = zip(range(len(got)), got, want)
    for place, one, other in pairs:
        if one != other:
            return f"[{place!r}] {difference(one, other)}"
    return f"has {len(got)} elements, not {len(want)}"


class Long(unittest.TestCase):
    def assertSame(self, got, want):
        found = difference(got, want)
        if found is not None:
            self.fail(found)


class Difference(Long):
    def test_the_first_is_reported(self):
        want = list(range(240_000))
        self.assertSame(list(want), want)
        got = list(want)
        got[200_000] = got[239_999] = -1
        for one, other, text in (
            (got, want, r"\[200000\] -1 is not 200000"),
            (want[:9], want, "has 9 elements, not 240000"),
            (({"a": want, "b": got}, 1), ({"a": want, "b": want}, 1), r"\[0\] \['b'\] \[200000\]"),
            ({"a": 1}, {"b": 1}, "has"),
            ([0], (0,), "is not"),
        ):
            with self.assertRaisesRegex(AssertionError, text):
                self.assertSame(one, other)


class Equality(Long):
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
            self.assertSame(got.unix.tolist(), want)
            got = rows.due(AFTER, AFTER + 6 * 3_600, 6, threads=threads)
            want = [AFTER + i % 60 * 60 + h * 3_600 for i in range(count) for h in range(6)]
            self.assertSame(got.unix.tolist(), want)
            self.assertSame(got.row.tolist(), [i for i in range(count) for _ in range(6)])


def with_lengths(rows, seed=9):
    """The rows with a length each, some of which `open` refuses."""
    pick = random.Random(seed)
    lengths = [None, None, "PT1H", "P1D", "P40D", "PT0S", "-PT1H", "1H"]
    return [(*row, pick.choice(lengths)) for row in rows]


class Lengths(Long):
    """`spans` gives what `overlapping` gives, row by row."""

    @classmethod
    def setUpClass(cls):
        more = [
            # January 1, 2024 is a Monday.
            ("rrule-value", "FREQ=WEEKLY;BYDAY=TU", "20240101T000000Z", None, None, None),
            # 01:30 occurs twice in New York on November 7, 2027.
            ("cron-posix-2017", "30 1 * * *", None, "America/New_York", "reject", "PT1H"),
            ("rrule-fragment", "DTSTART:20270101T000000Z\nDURATION:PT1H", None, None, None, "PT1H"),
            ("rrule-fragment", "DTSTART:99991231T230000Z\nDURATION:PT2H", None, None, None, None),
        ]
        cls.rows = with_lengths(population(2_000)) + more
        columnar = occura.Rows(*columns(cls.rows))
        cls.sources = [columnar, columnar.open()]

    def test_spans(self):
        # The spring and autumn changes of New York, and the end of the calendar.
        last = 253_402_214_400  # 9999-12-31T00:00:00Z
        autumn = 1_825_545_600  # 2027-11-07T00:00:00Z
        windows = [(AFTER, AFTER + DAY), (autumn, autumn + DAY), (last, last + 86_000)]
        seen = set()
        for (start, end), max_items, effort in itertools.chain(
            ((window, n, 100_000) for window in windows for n in (1, 40)),
            ((windows[0], n, 100_000) for n in (0, 65_537, 2**32 - 1)),
            [(windows[0], 3, 0)],
        ):
            pages = [
                single(row, lambda s: s.overlapping(start, end, max_items, effort=effort))
                for row in self.rows
            ]
            entries = [
                (i, *item)
                for i, (_, _, page) in enumerate(pages)
                if page
                for item in page.items
            ]
            more = [page is not None and page.more is not None for _, _, page in pages]
            seen |= {status for status, _, _ in pages}
            for source in self.sources:
                for threads in (1, 4):
                    got = source.spans(start, end, max_items, effort=effort, threads=threads)
                    self.assertEqual(got.status.tolist(), [p[0] for p in pages])
                    self.assertEqual(got.reason.tolist(), [p[1] for p in pages])
                    self.assertEqual(got.more.tolist(), more)
                    found = zip(got.row, got.key, got.start, got.end, strict=True)
                    self.assertEqual(list(found), entries)
                    self.assertIsNone(got.resume)
        # Every status of a batch `spans` but not-attempted.
        self.assertEqual(seen, {0, 3, 4, 5, 6, 7, 8, 9, 10, 11})

    def test_datetime_window(self):
        window = [datetime.fromtimestamp(t, UTC) for t in (AFTER, AFTER + DAY)]
        for source in self.sources:
            want, got = source.spans(AFTER, AFTER + DAY, 2), source.spans(*window, 2)
            self.assertEqual(lists(got), lists(want))
            with self.assertRaises(TypeError):
                source.spans(AFTER, window[1], 2)

    def test_columns(self):
        for source in self.sources:
            got = source.spans(AFTER, AFTER + DAY, 2)
            for name, format in (
                ("status", "I"),
                ("reason", "I"),
                ("more", "?"),
                ("row", "q"),
                ("key", "q"),
                ("start", "q"),
                ("end", "q"),
            ):
                column = getattr(got, name)
                self.assertEqual((column.format, column.readonly), (format, True), name)

    def test_entries_that_do_not_fit(self):
        for source in self.sources:
            want, _ = lists(source.spans(AFTER, AFTER + DAY, 3))
            rows = want["row"]
            count = len(self.rows)
            for most, asked in ((3, 60), (500, count), (len(rows) - 1, count), (len(rows), count)):
                first = count - asked
                for threads in (1, 3):
                    got = {name: [] for name in ("row", "key", "start", "end")}
                    at, calls = first, 0
                    while at is not None:
                        part = source.spans(
                            AFTER,
                            AFTER + DAY,
                            3,
                            max_entries=most,
                            rows=range(at, count),
                            threads=threads,
                        )
                        self.assertLessEqual(len(part.row), most)
                        done = count if part.resume is None else part.resume
                        self.assertGreater(done, at)
                        self.assertEqual(part.status.tolist()[done - at :], [12] * (count - done))
                        self.assertEqual(part.more.tolist()[: done - at], want["more"][at:done])
                        for name, values in got.items():
                            values.extend(getattr(part, name))
                        at, calls = part.resume, calls + 1
                    keep = [i for i, row in enumerate(rows) if row >= first]
                    for name, values in got.items():
                        self.assertEqual(values, [want[name][i] for i in keep], name)
                    self.assertEqual(calls > 1, most < len(keep))

    def test_more_rows_than_a_block_and_more_entries_than_its_room(self):
        count = 40_000
        text = [f"{i % 60} * * * *" for i in range(count)]
        rows = occura.Rows("cron-kubernetes", text, length="PT1M")
        starts = [AFTER + i % 60 * 60 + h * 3_600 for i in range(count) for h in range(6)]
        for threads in (1, 4):
            got = rows.spans(AFTER, AFTER + 6 * 3_600, 6, threads=threads)
            self.assertSame(got.start.tolist(), starts)
            self.assertSame(got.key.tolist(), starts)
            self.assertSame(got.end.tolist(), [t + 60 for t in starts])
            self.assertSame(got.row.tolist(), [i for i in range(count) for _ in range(6)])

    def test_the_length_column(self):
        text = ["0 9 * * *"] * 2
        for length in ("PT1H", ["PT1H", "PT1H"], iter(["PT1H", "PT1H"])):
            rows = occura.Rows("cron-vixie", text, None, None, None, length)
            got = rows.spans(0, DAY, 1)
            self.assertEqual(got.end.tolist(), [36_000] * 2)
        got = occura.Rows("cron-vixie", text, length=[None, "PT1M"]).spans(0, DAY, 1)
        self.assertEqual(got.end.tolist(), [32_400, 32_460])
        with self.assertRaisesRegex(ValueError, "length has 1 rows, not 2"):
            occura.Rows("cron-vixie", text, length=["PT1H"])
        with self.assertRaisesRegex(TypeError, "length in row 1 has type"):
            occura.Rows("cron-vixie", text, length=[None, 3_600])
        # A length changes no other query.
        with_length = occura.Rows("cron-vixie", text, length="P1D").next(AFTER)
        self.assertEqual(with_length.unix, occura.Rows("cron-vixie", text).next(AFTER).unix)

    def test_limits(self):
        rows = occura.Rows("cron-vixie", ["* * * * *"] * 5)
        for source in (rows, rows.open()):
            with self.assertRaisesRegex(ValueError, "max_entries is less than max_items"):
                source.spans(0, 60, 5, max_entries=4)
            got = source.spans(0, 60, 1, effort=10, call_effort=39)
            self.assertEqual((got.status.tolist()[3:], got.resume), ([12, 12], 3))
            self.assertEqual(source.spans(0, 60, 1, rows=range(3, 5)).row.tolist(), [3, 4])
            for wrong in (-1, 2**32):
                with self.assertRaises(OverflowError):
                    source.spans(0, 60, wrong)


def lists(result):
    """Every column of a result, and `resume`."""
    names = [n for n in dir(result) if not n.startswith("_") and n != "best"]
    out = {name: getattr(result, name) for name in names}
    if hasattr(result, "best"):
        out["best"] = list(zip(result.best.row, result.best.unix, strict=True))
    resume = out.pop("resume")
    return {k: v if k == "best" else v.tolist() for k, v in out.items()}, resume


class Parts(Long):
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
        yield lambda rows, last, **o: source.spans(AFTER, AFTER + DAY, 3, rows=rows, **o)

    def test_threads_and_sources_agree(self):
        every = range(self.count)
        for calls in zip(*(self.calls(source) for source in self.sources), strict=True):
            want = lists(calls[0](every, None))
            self.assertIsNone(want[1])
            for call in calls:
                for threads in (1, 2, 4):
                    self.assertSame(lists(call(every, None, threads=threads)), want)

    def test_the_reductions_against_sorted(self):
        """The expected results come from `next` and plain Python."""
        for source in self.sources:
            got = source.next(AFTER)
            found = [(t, i) for i, t in enumerate(got.unix) if got.status[i] == 0]
            self.assertLess(len(set(t for t, _ in found)), len(found) / 2)
            for most in (0, 1, 300, len(found), len(found) + 9, 2**62):
                best = source.earliest(AFTER, most, threads=3).best
                want = sorted(found)[:most]
                self.assertSame(list(zip(best.unix, best.row, strict=True)), want)
                self.assertEqual(len(best), len(want))
            least = {}
            for entry in sorted(found, reverse=True):
                least[self.group[entry[1]]] = entry
            want = [least.get(g, (0, -1)) for g in range(self.groups)]
            self.assertEqual(want[-1], (0, -1))
            best = source.least(AFTER, self.group, self.groups, threads=3).best
            self.assertSame(list(zip(best.unix, best.row, strict=True)), want)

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
            self.assertSame(rest, [12] * len(rest))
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
                        self.assertSame(got, want)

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
                    self.assertSame(got["row"], [rows[i] for i in at])
                    self.assertSame(got["unix"], [want["unix"][i] for i in at])
                    for name in ("status", "reason", "more"):
                        self.assertSame(got[name], want[name][first:])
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
                        self.assertSame(getattr(got, name).tolist(), want[name][: ends[done - 1]])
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


class OneRow(unittest.TestCase):
    def test_a_row_is_a_schedule_of_its_own(self):
        rows = occura.Rows("cron-posix-2017", ["0 9 * * *", "bad", "0 9 * * *"])
        batch = rows.open()
        first, last = batch.row(0), batch.row(numpy.int64(2))
        del batch
        # 1970-01-01 09:00:00 UTC.
        self.assertEqual((first.next(0), last.next(0)), (32_400, 32_400))

    def test_a_row_that_did_not_open_raises(self):
        batch = occura.Rows("cron-posix-2017", ["0 9 * * *", "bad"]).open()
        status = batch.next(0).status[1]
        with self.assertRaises(occura.OccuraError) as caught:
            batch.row(1)
        self.assertEqual(caught.exception.status, status)

    def test_a_number_that_is_not_a_row(self):
        batch = occura.Rows("cron-posix-2017", ["0 9 * * *"]).open()
        for row in (-1, 1):
            with self.assertRaises(IndexError):
                batch.row(row)
        with self.assertRaises(OverflowError):
            batch.row(2**63)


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
        event = "BEGIN:VEVENT\nUID:{}\nDTSTART:20240101T000000Z\nRRULE:FREQ=DAILY\nEND:VEVENT\n"
        events = "".join(map(event.format, range(60_000)))
        file = f"BEGIN:VCALENDAR\n{events}END:VCALENDAR\n".encode()
        calls = [
            lambda: rows.next(AFTER),
            lambda: kept.next(AFTER),
            many.open,
            lambda: occura.open_calendar(file),
        ]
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
            for call, threads in itertools.product((batch.due, batch.spans), (1, 2)):
                begin = time.perf_counter()
                signal.setitimer(signal.ITIMER_REAL, 0.05)
                with self.assertRaises(Stop):
                    call(0, 40 * DAY, 60_000, threads=threads)
                self.assertLess(time.perf_counter() - begin, 5)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, old)


if __name__ == "__main__":
    unittest.main()
