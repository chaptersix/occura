"""Calendar files. Expected values are derived by hand from docs/icalendar.md
and docs/host.md. File A is that of docs/icalendar.md."""

import mmap
import unittest
from datetime import datetime, timezone
from itertools import repeat

import numpy
import occura

UTC = timezone.utc
A = [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Example//EN",
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "DTSTAMP:20240601T000000Z",
    "DTSTART;TZID=America/New_York:20240603T120000",
    "DTEND;TZID=America/New_York:20240603T130000",
    "RRULE:FREQ=DAILY;COUNT=5",
    "END:VEVENT",
    "END:VCALENDAR",
]
# The first and second start of file A: 12:00 in New York is 16:00 in UTC.
FIRST, SECOND = 1_717_430_400, 1_717_516_800
BEFORE = datetime(2024, 6, 1, tzinfo=UTC)


def joined(lines):
    return b"".join((s if isinstance(s, bytes) else s.encode()) + b"\r\n" for s in lines)


def changed(line=None, by=None, after=()):
    """File A with `line` replaced, or `after` added behind it."""
    lines = list(A)
    lines[line - 1 : line] = [lines[line - 1] if by is None else by, *after]
    return joined(lines)


def event(uid, *lines):
    return ["BEGIN:VEVENT", f"UID:{uid}", *lines, "END:VEVENT"]


def wrapped(*lines):
    return joined(["BEGIN:VCALENDAR", *lines, "END:VCALENDAR"])


def columns(calendar):
    return (
        calendar.kind,
        calendar.uid,
        calendar.method,
        calendar.line.tolist(),
        calendar.fault_line.tolist(),
        calendar.next(0).unix.tolist(),
    )


class Forms(unittest.TestCase):
    def test_every_form_of_a_file_agrees(self):
        text = changed(5, "UID:caf\u00e9 \U0001f4c5").decode()
        octets = text.encode()
        want = (("VEVENT",), ("caf\u00e9 \U0001f4c5",), (None,), [4], [0], [FIRST])
        with mmap.mmap(-1, len(octets)) as mapped:
            mapped.write(octets)
            for form in (
                text,
                octets,
                bytearray(octets),
                memoryview(octets),
                memoryview(b"".join(bytes([c, 0]) for c in octets))[::2],
                numpy.frombuffer(octets, "u1"),
                mapped,
            ):
                self.assertEqual(columns(occura.open_calendar(form)), want, type(form))

    def test_other_types(self):
        for wrong in (None, 3, [65], numpy.zeros(3, "i8")):
            with self.assertRaisesRegex(TypeError, "text has type .*, not bytes or str"):
                occura.open_calendar(wrong)
        with self.assertRaisesRegex(ValueError, "text has no UTF-8 form"):
            occura.open_calendar("\ud800")

    def test_a_fold_inside_a_character(self):
        calendar = occura.open_calendar(changed(5, b"UID:caf\xc3\r\n \xa9"))
        self.assertEqual(columns(calendar)[1:], (("caf\u00e9",), (None,), [4], [0], [FIRST]))

    def test_octets_that_are_not_utf8(self):
        got = occura.open_calendar(changed(9, after=[b"SUMMARY:Caf\xe9"]))
        self.assertEqual(got.fault_line.tolist(), [10])
        self.assertEqual(got.next(0).reason.tolist(), [121])
        with self.assertRaises(occura.Invalid) as caught:
            occura.open_calendar(changed(3, b"X-WR-CALNAME:Caf\xe9"))
        self.assertEqual((caught.exception.reason, caught.exception.line), (121, 3))

    def test_the_caller_can_change_its_buffer(self):
        octets = bytearray(joined(A))
        calendar = occura.open_calendar(octets)
        octets.clear()
        self.assertEqual(calendar.next(0).unix.tolist(), [FIRST])


class Zones(unittest.TestCase):
    """12:00 in New York is 16:00Z, and 11:00Z at the +0100 of the file."""

    def file(self, name, offset="+0100"):
        return wrapped(
            "BEGIN:VTIMEZONE",
            f"TZID:{name}",
            "BEGIN:STANDARD",
            "DTSTART:20240101T000000",
            "TZOFFSETFROM:+0100",
            f"TZOFFSETTO:{offset}",
            "END:STANDARD",
            "END:VTIMEZONE",
            *event("a", f"DTSTART;TZID={name}:20240603T120000"),
        )

    def test_each_choice(self):
        new_york, file = ([0], [FIRST]), ([0], [FIRST - 5 * 3600])
        def answer(name, *zones, **named):
            states = occura.open_calendar(self.file(name), *zones, **named).next(0)
            return states.status.tolist(), states.unix.tolist()

        missing = [5], [0]
        for zones, known, unknown in (
            ({}, new_york, missing),
            ({"zones": "bundled"}, new_york, missing),
            ({"zones": "unknown"}, new_york, file),
            ({"zones": "file"}, file, file),
        ):
            with self.subTest(zones):
                self.assertEqual(answer("America/New_York", **zones), known)
                self.assertEqual(answer("Depot", **zones), unknown)
        # In the order of the other arguments.
        self.assertEqual(answer("Depot", None, None, "file"), file)

    def test_a_fault_names_the_definition(self):
        calendar = occura.open_calendar(self.file("Depot", "+01"), zones="file")
        # TZOFFSETTO is line 7 and the event begins in line 10.
        self.assertEqual(calendar.fault_line.tolist(), [7])
        self.assertEqual(calendar.line.tolist(), [10])
        self.assertEqual(calendar.next(0).reason.tolist(), [256])

    def test_other_values(self):
        for wrong in ("", "Bundled", "always"):
            with self.assertRaises(occura.Unsupported) as caught:
                occura.open_calendar(joined(A), zones=wrong)
            self.assertEqual((caught.exception.reason, caught.exception.line), (8, None))
        with self.assertRaises(TypeError):
            occura.open_calendar(joined(A), zones=None)


class Rows(unittest.TestCase):
    def test_columns(self):
        calendar = occura.open_calendar(
            joined(A)
            + wrapped(
                "METHOD:REQUEST",
                *event("b", "DTSTART:20240603T160000Z"),
                *event("", "DTSTART:20240603T160000Z"),
                "BEGIN:VTODO",
                "UID:a@example.com",
                "END:VTODO",
                "BEGIN:VJOURNAL",
                "UID:j",
                "END:VJOURNAL",
            )
        )
        self.assertIsInstance(calendar, occura.Batch)
        self.assertEqual(len(calendar), 5)
        self.assertEqual(calendar.kind, ("VEVENT", "VEVENT", "VEVENT", "VTODO", "VJOURNAL"))
        self.assertEqual(calendar.uid, ("a@example.com", "b", None, "a@example.com", "j"))
        self.assertEqual(calendar.method, (None, *repeat("REQUEST", 4)))
        self.assertIs(calendar.method[1], calendar.method[4])
        # The second object begins in line 12.
        self.assertEqual(calendar.line.tolist(), [4, 14, 18, 22, 25])
        self.assertEqual(calendar.fault_line.tolist(), [0, 0, 0, 0, 0])
        for column in (calendar.line, calendar.fault_line):
            self.assertEqual((column.format, column.readonly), ("q", True))
        self.assertFalse(hasattr(occura.Rows("cron-vixie", []).open(), "uid"))

    def test_the_calls_of_a_batch(self):
        calendar = occura.open_calendar(joined(A))
        got = calendar.next(BEFORE)
        self.assertEqual((got.status.tolist(), got.unix.tolist()), ([0], [FIRST]))
        got = calendar.earliest([FIRST], 1)
        self.assertEqual((got.best.row.tolist(), got.best.unix.tolist()), ([0], [SECOND]))
        got = calendar.least(FIRST, [1], 2)
        self.assertEqual(got.best.row.tolist(), [-1, 0])
        got = calendar.due(FIRST, SECOND, 5, threads=2)
        self.assertEqual((got.row.tolist(), got.unix.tolist()), ([0], [FIRST]))
        # In progress at the start of the window.
        got = calendar.spans(FIRST + 1, SECOND, 5, rows=range(1))
        entry = (got.key.tolist(), got.start.tolist(), got.end.tolist())
        self.assertEqual(entry, ([FIRST], [FIRST], [FIRST + 3_600]))

    def test_zone_and_policy(self):
        # 02:30 on March 10, 2024 is in a gap: 07:30Z with the offset before it.
        file = wrapped(*event("a", "DTSTART:20240310T023000"))
        got = occura.open_calendar(file)
        self.assertEqual((got.next(0).status.tolist(), got.fault_line.tolist()), ([5], [2]))
        got = occura.open_calendar(file, "America/New_York")
        self.assertEqual(got.next(0).unix.tolist(), [1_710_055_800])
        got = occura.open_calendar(file, zone="America/New_York", policy="reject")
        self.assertEqual(got.next(0).status.tolist(), [10])

    def test_a_file_without_events(self):
        got = occura.open_calendar(wrapped())
        self.assertEqual(columns(got), ((), (), (), [], [], []))

    def test_a_file_of_faulty_events(self):
        count = 100
        lines = [s for i in range(count) for s in event(i, "DTSTART:20240631")]
        got = occura.open_calendar(wrapped(*lines))
        self.assertEqual(got.uid, tuple(map(str, range(count))))
        begins = [2 + 4 * i for i in range(count)]
        self.assertEqual(got.line.tolist(), begins)
        # A fault of the master names its BEGIN line.
        self.assertEqual(got.fault_line.tolist(), begins)
        answers = got.earliest(0, 5)
        self.assertEqual(set(answers.status), {3})
        self.assertEqual(len(answers.best), 0)


class OneRow(unittest.TestCase):
    def test_a_row_of_a_calendar(self):
        calendar = occura.open_calendar(joined(A))
        row = calendar.row(0)
        self.assertEqual(row.next(FIRST), SECOND)
        page = row.overlapping(FIRST, SECOND + 1, 1)
        self.assertEqual(page.more, (FIRST, FIRST))
        rest = row.resume_overlapping(FIRST, SECOND + 1, *page.more, 5)
        self.assertEqual(rest.items[0][:2], (SECOND, SECOND))
        with self.assertRaises(occura.Unsupported):
            row.end_of(FIRST)


class Faults(unittest.TestCase):
    def fault(self, text, kind, **options):
        with self.assertRaises(occura.OccuraError) as caught:
            occura.open_calendar(text, **options)
        error = caught.exception
        self.assertIs(type(error), kind)
        return error

    def test_faults_of_the_stream(self):
        for text, kind, reason, line in (
            ("", occura.Invalid, 249, 1),
            (b"", occura.Invalid, 249, 1),
            (joined(A[:-1]), occura.Invalid, 249, 1),
            (changed(2, "VERSION:1.0"), occura.Unsupported, 250, 2),
            (changed(3, "CALSCALE:JULIAN"), occura.Unsupported, 251, 3),
            (changed(3, "VERSION:2.0"), occura.Invalid, 252, 3),
            # The size comes before everything else.
            (bytes(16_777_217), occura.InputLimit, 0, 1),
        ):
            error = self.fault(text, kind)
            self.assertEqual((error.reason, error.line), (reason, line))
            self.assertIn(f"line {line}: ", str(error))

    def test_faults_outside_the_file(self):
        error = self.fault(joined(A), occura.MissingZone, zone="Mars/Olympus")
        self.assertEqual((error.line, str(error)), (None, "missing-zone"))
        error = self.fault(joined(A), occura.Unsupported, policy="sometimes")
        self.assertEqual((error.reason, error.line), (3, None))
        with self.assertRaises(occura.Invalid) as caught:
            occura.open("cron-posix-2017", "60 * * * *")
        self.assertIsNone(caught.exception.line)
        self.assertIsNone(occura.OccuraError.line)

    def test_faults_of_a_row(self):
        override = ["RECURRENCE-ID;TZID=America/New_York:20240604T120000", "SEQUENCE:x"]
        for text, reason, line in (
            # An override without a UID.
            (changed(5, "RECURRENCE-ID:20240604T160000Z"), 253, 4),
            (changed(5, after=["UID:b"]), 252, 6),
            # Lines 11 to 15.
            (changed(10, after=event("a@example.com", *override)), 254, 14),
            (changed(10, after=event("a@example.com", "DTSTART:20240610T160000Z")), 255, 11),
        ):
            calendar = occura.open_calendar(text)
            got = calendar.next(0)
            self.assertEqual((got.status.tolist(), got.reason.tolist()), ([3], [reason]))
            self.assertEqual(calendar.fault_line.tolist(), [line])


if __name__ == "__main__":
    unittest.main()
