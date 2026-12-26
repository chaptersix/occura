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
    if kind == "due":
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
        """A new list needs a runner here. `calendars` has none yet."""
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
