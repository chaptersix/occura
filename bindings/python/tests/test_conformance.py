"""Run host/conformance.json through the package. See docs/testing.md."""

import json
import unittest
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


class Conformance(unittest.TestCase):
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
