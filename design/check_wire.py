"""Structural checks only. No source-language evaluation."""
import json
from pathlib import Path

from jsonschema import Draft202012Validator

ROOT = Path(__file__).parent


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate field")
        result[key] = value
    return result


def load(name):
    return json.loads((ROOT / name).read_text(encoding="utf-8"), object_pairs_hook=unique)


schema = load("schedule.schema.json")
Draft202012Validator.check_schema(schema)
validator = Draft202012Validator(schema)
example = load("example.json")
source = example["include"][0]
validator.validate(example)
assert json.loads(json.dumps(source))["text"].encode() == (
    b"DTSTART:20250101T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20250102T090000Z\r\n"
)
empty = {"version": 1, "include": [], "exclude": []}
validator.validate(empty)
cron = dict(language="cronie-five-v1", profile="explicit-v1", text="0 9 1 * MON",
            zone="America/New_York", tzdb="2025a", gap="skip", overlap="both")
temporal = dict(language="temporal-cron-v1", profile="temporal-calendar-v1",
                text="0 9 1 * MON 2030", zone="America/New_York", tzdb="2025a")
quartz = dict(cron, language="quartz-v1", text="0 0 9 ? * MON#2")
validator.validate(dict(example, include=[cron, quartz], exclude=[temporal]))
for bad in [
    dict(example, version=2), dict(example, extra=True), {"version": 1},
    dict(example, include=[source] * 257),
    dict(example, include=[dict(source, language="unknown")]),
    dict(example, include=[dict(source, text="")]),
    dict(example, exclude=[dict(temporal, gap="error")]),
    dict(example, exclude=[dict(cron, profile="temporal-calendar-v1")]),
    dict(example, include=[{k: v for k, v in cron.items() if k != "tzdb"}]),
    dict(example, include=[{k: v for k, v in quartz.items() if k != "overlap"}]),
]:
    if validator.is_valid(bad):
        raise AssertionError(bad)
try:
    json.loads('{"version":1,"version":2}', object_pairs_hook=unique)
except ValueError:
    pass
else:
    raise AssertionError("duplicate accepted")
print("Wire fixtures passed")
