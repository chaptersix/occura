"""Run host/conformance.json through the package. See docs/testing.md."""

import json
import unittest
from collections import Counter
from pathlib import Path

import occura

FILE = Path(__file__).parents[3] / "host" / "conformance.json"


def number(value):
    """Page and truth values in the form of the file."""
    if isinstance(value, occura.Page):
        return {"items": list(value.items), "more": value.more}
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


def batch(source, query, rows):
    """Status, reason and value of each row. A page is as in the file."""
    effort = query["row_effort"]
    if query["call"] == "due":
        window = query["start"], query["end"]
        got = source.due(*window, query["max_items"], effort=effort)
        items = [[] for _ in range(rows)]
        for row, unix in zip(got.row, got.unix):
            items[row].append(unix)
        values = [
            {"items": page, "more": page[-1] if more else None}
            for page, more in zip(items, got.more)
        ]
    else:
        # `earliest` and `least` give each row what `next` does.
        got = source.next(query["after"], effort=effort)
        values = got.unix
    return [
        (status, reason, value if status == 0 else None)
        for status, reason, value in zip(got.status, got.reason, values)
    ]


class Conformance(unittest.TestCase):
    def test_every_batch(self):
        """The rows of every batch call, kept and streamed.

        The package has no limit for a call, no room for pairs and neither
        reduction. So a row that the file leaves to a later call is answered at
        once, and `resume` and `best` have nothing to be compared with. The
        output counts what is left out.
        """
        file = json.loads(FILE.read_text(encoding="utf-8"))
        self.assertGreater(len(file["batches"]), 0)
        names = occura.STATUS_NAMES.items()
        left = {number for number, name in names if name == "not-attempted"}
        calls, stopped = Counter(), 0
        for case in file["batches"]:
            asked, answered = set(), set()
            for i, call in enumerate(case["calls"]):
                query, expect = call["query"], call["expect"]
                self.assertIn(query["call"], {"next", "due", "earliest", "least"})
                calls[query["call"]] += 1
                stopped += expect["resume"] is not None
                asked.update(range(query["from"], query["to"]))
                rows = case["rows"][query["from"] : query["to"]]
                self.assertEqual(len(rows), len(expect["rows"]))
                names = ("format", "text", "start", "zone", "policy")
                columns = occura.Rows(*(column(rows, name) for name in names))
                for source in (columns, columns.open()):
                    got = batch(source, query, len(rows))
                    self.assertEqual(len(got), len(rows))
                    for row, (one, want) in enumerate(zip(got, expect["rows"])):
                        if want["status"] in left:
                            continue
                        answered.add(query["from"] + row)
                        status, reason, value = one
                        with self.subTest(case["name"], call=i, row=row):
                            self.assertEqual(status, want["status"])
                            self.assertEqual(value, want.get("value"))
                            self.assertEqual(reason, want.get("reason", reason))
            # Every row that is asked for is compared in some call. One case is about
            # the limit of a call alone and answers no row.
            if case["name"] != "batch-next-nothing-attempted":
                self.assertEqual(answered, asked, case["name"])
        print(
            f"\nbatches: {len(file['batches'])} cases, calls {dict(calls)}. Not bound: "
            f"earliest and least, so {calls['earliest'] + calls['least']} calls are "
            f"compared by row without `best`, and the limits of a call, so {stopped} "
            "calls are compared without `resume`"
        )

    def test_every_case(self):
        file = json.loads(FILE.read_text(encoding="utf-8"))
        self.assertEqual(file["version"], 1)
        self.assertGreater(len(file["cases"]), 0)
        running = occura.versions().tzdb
        for case in file["cases"]:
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


if __name__ == "__main__":
    unittest.main()
