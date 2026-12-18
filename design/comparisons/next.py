"""python-dateutil comparison only."""
from datetime import datetime
from time import perf_counter_ns
from zoneinfo import ZoneInfo
from dateutil.rrule import DAILY, rrule

for name in ("UTC", "America/New_York"):
    zone = ZoneInfo(name)
    rule = rrule(DAILY, dtstart=datetime(1990, 1, 1, 9, tzinfo=zone), cache=False)
    cursor = datetime(2050, 1, 1, 9, tzinfo=ZoneInfo("UTC")).astimezone(zone)
    samples = []
    for i in range(102):
        start = perf_counter_ns()
        hit = rule.after(cursor, inc=False)
        elapsed = perf_counter_ns() - start
        assert hit == datetime(2050, 1, 2 if name == "UTC" else 1, 9, tzinfo=zone)
        if i:
            samples.append(elapsed)
    samples.sort()
    print("dateutil", name, *(samples[i] for i in (50, 95, 99, 100)), sep=",")
