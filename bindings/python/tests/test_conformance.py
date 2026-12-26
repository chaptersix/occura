"""Run host/conformance.json through the package. See docs/testing.md."""

import json
import unittest
from pathlib import Path

import occura

FILE = Path(__file__).parents[3] / "host" / "conformance.json"


def number(value):
    """Pages, instants and truth values in the form of the file."""
    if isinstance(value, occura.Page):
        return {"items": list(value.items), "more": value.more}
    if isinstance(value, occura.Spans):
        items = [list(item) for item in value.items]
        more = None if value.more is None else list(value.more)
        return {"items": items, "more": more}
    return value


def answer(case):
    """Whether `open` succeeded, the status, the reason and the value."""
    given = case["open"]
    try:
        schedule = occura.open(
            given["format"],
            given["text"],
            start=given["start"],
            zone=given["zone"],
            policy=given["policy"],
            length=given["length"],
        )
    except occura.OccuraError as error:
        return False, error.status, error.reason, None
    if case["query"] is None:
        return True, 0, 0, None
    query = dict(case["query"])
    # An unknown call is an AttributeError and fails the test.
    call = getattr(schedule, query.pop("call"))
    try:
        return True, 0, 0, number(call(**query))
    except occura.OccuraError as error:
        return True, error.status, error.reason, None


def column(rows, name):
    return [row[name] for row in rows]


def batch(source, query, best):
    """The rows, `resume` and `best` of a call as in the file, and its `best`
    to pass on. The fields of `query` that are left over are an error."""
    query = dict(query)
    kind, first, end = (query.pop(name) for name in ("call", "from", "to"))
    options = {
        "effort": query.pop("row_effort"),
        "call_effort": query.pop("call_effort"),
        "rows": range(first, end),
    }
    if kind == "spans":
        got = source.spans(max_entries=query.pop("room"), **query, **options)
        items = [[] for _ in range(end - first)]
        for row, *item in zip(got.row, got.key, got.start, got.end, strict=True):
            items[row - first].append(item)
        values = [
            {"items": page, "more": [page[-1][1], page[-1][0]] if more else None}
            for page, more in zip(items, got.more, strict=True)
        ]
    elif kind == "due":
        got = source.due(max_pairs=query.pop("room"), **query, **options)
        items = [[] for _ in range(end - first)]
        for row, unix in zip(got.row, got.unix, strict=True):
            items[row - first].append(unix)
        values = [
            {"items": page, "more": page[-1] if more else None}
            for page, more in zip(items, got.more, strict=True)
        ]
    elif kind == "next":
        got = source.next(**query, **options)
        values = got.unix
    elif kind in ("earliest", "least"):
        got = getattr(source, kind)(best=best, **query, **options)
        values, best = got.unix, got.best
    else:
        raise AssertionError(f"unknown call {kind}")
    rows = [
        (status, reason, value if status == 0 else None)
        for status, reason, value in zip(got.status, got.reason, values, strict=True)
    ]
    found = None
    if kind in ("earliest", "least"):
        pairs = zip(best.row, best.unix, strict=True)
        found = [None if row == -1 else [row, unix] for row, unix in pairs]
    return rows, got.resume, found, best


def files(given):
    """Every form of a calendar file that `open_calendar` takes."""
    given = dict(given)
    options = {name: given.pop(name) for name in ("zone", "policy")}
    if "zones" in given:
        options["zones"] = given.pop("zones")
    ((member, value),) = given.items()
    if member == "text":
        texts = [value, value.encode()]
    elif member == "octets":
        texts = [bytes.fromhex(value)]
    else:
        raise AssertionError(f"unknown member {member}")
    return texts, options


def opened(text, options):
    """The calendar and what the file says of it, but each reason."""
    try:
        calendar = occura.open_calendar(text, **options)
    except occura.OccuraError as error:
        return None, {"status": error.status, "reason": error.reason, "line": error.line}
    # Without effort a call says nothing but the fault of a row.
    states = calendar.next(0, effort=0)
    columns = zip(
        states.status,
        states.reason,
        calendar.kind,
        calendar.uid,
        calendar.method,
        calendar.line,
        calendar.fault_line,
        strict=True,
    )
    rows = [
        {
            "status": status if fault_line else 0,
            "reason": reason if fault_line else 0,
            "type": kind,
            "uid": uid,
            "method": method,
            "line": line,
            "fault_line": fault_line or None,
        }
        for status, reason, kind, uid, method, line, fault_line in columns
    ]
    return calendar, {"status": 0, "reason": 0, "rows": rows}


def without_reason(got, want):
    """`got`, with a reason only if the file states one."""
    return {k: v for k, v in got.items() if k != "reason" or k in want}


class Conformance(unittest.TestCase):
    def check(self, file, cases):
        """Run single calls and compare every member of each expectation."""
        running = occura.versions().tzdb
        for case in cases:
            with self.subTest(case["name"]):
                expect = case["expect"]
                self.assertLessEqual(expect.keys(), {"status", "reason", "value"})
                opened, status, reason, value = answer(case)
                if "reason" not in expect:
                    reason = None
                got = (opened, status, reason, value)
                want = (
                    case["query"] is not None,
                    expect["status"],
                    expect.get("reason"),
                    expect.get("value"),
                )
                message = f"{case['name']}: file tzdb {file['tzdb']}, running {running}"
                self.assertEqual(got, want, message)
                self.assertIs(type(value), type(expect.get("value")), message)

    def test_every_list_is_known(self):
        """A new list needs a runner here."""
        file = json.loads(FILE.read_text(encoding="utf-8"))
        known = {"version", "tzdb", "cases", "batches", "spans", "calendars"}
        self.assertEqual(file.keys(), known)

    def test_every_batch(self):
        """Every batch call, kept and streamed."""
        file = json.loads(FILE.read_text(encoding="utf-8"))
        self.assertGreater(len(file["batches"]), 0)
        for case in file["batches"]:
            names = ("format", "text", "start", "zone", "policy", "length")
            columns = occura.Rows(*(column(case["rows"], name) for name in names))
            for source in (columns, columns.open()):
                self.check_calls(case, source)

    def check_calls(self, case, source):
        """Make the calls of a case in order."""
        best = None
        for i, call in enumerate(case["calls"]):
            expect = call["expect"]
            self.assertLessEqual(expect.keys(), {"rows", "resume", "best"})
            rows, resume, found, best = batch(source, call["query"], best)
            with self.subTest(case["name"], call=i):
                self.assertEqual(resume, expect["resume"])
                self.assertEqual(found, expect.get("best"))
                self.assertEqual(len(rows), len(expect["rows"]))
            for row, (one, want) in enumerate(zip(rows, expect["rows"])):
                status, reason, value = one
                with self.subTest(case["name"], call=i, row=row):
                    self.assertEqual(status, want["status"])
                    self.assertEqual(value, want.get("value"))
                    self.assertEqual(reason, want.get("reason", reason))

    def test_every_calendar(self):
        """The `calendars` list: `open_calendar` and calls over its rows."""
        file = json.loads(FILE.read_text(encoding="utf-8"))
        running = occura.versions().tzdb
        self.assertGreater(len(file["calendars"]), 0)
        for case in file["calendars"]:
            self.assertEqual(
                case.keys(), {"name", "source", "why", "open", "expect", "calls"}
            )
            texts, options = files(case["open"])
            for text in texts:
                with self.subTest(case["name"], form=type(text)):
                    message = f"file tzdb {file['tzdb']}, running {running}"
                    calendar, got = opened(text, options)
                    want = case["expect"]
                    got = without_reason(got, want)
                    if "rows" in got and "rows" in want:
                        pairs = zip(got["rows"], want["rows"])
                        # A row too many stays in `got`, and so is reported.
                        got["rows"][: len(want["rows"])] = [
                            without_reason(*pair) for pair in pairs
                        ]
                    self.assertEqual(got, want, message)
                    if calendar is not None:
                        self.check_calls(case, calendar)
                    else:
                        self.assertEqual(case["calls"], [])

    def test_spans(self):
        """The `spans` list: lengths, `overlapping`, `resume_overlapping` and
        `end_of`."""
        file = json.loads(FILE.read_text(encoding="utf-8"))
        self.assertGreater(len(file["spans"]), 0)
        self.check(file, file["spans"])

    def test_every_case(self):
        file = json.loads(FILE.read_text(encoding="utf-8"))
        self.assertEqual(file["version"], 1)
        self.assertGreater(len(file["cases"]), 0)
        self.check(file, file["cases"])


if __name__ == "__main__":
    unittest.main()
