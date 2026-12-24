"""Compare the package with python-dateutil and croniter, and measure batches.

Every measurement runs in its own process, one after the other, because peak
memory and warm caches carry over. Run `mise run python-bench` on an idle Linux
machine. docs/performance.md has the results.
"""

import subprocess
import sys
from datetime import datetime, timedelta, timezone
from time import perf_counter_ns

UTC = timezone.utc
NEW_YORK = "America/New_York"
# As in design/batch.rs.
AFTER = int(datetime(2027, 1, 15, 9, tzinfo=UTC).timestamp())
ROWS = 1_000_000


def timed(calls, ask):
    """The p50, p95, p99 and slowest of `calls` in ns, after one more."""
    samples = []
    for _ in range(calls + 1):
        begin = perf_counter_ns()
        ask()
        samples.append(perf_counter_ns() - begin)
    samples = sorted(samples[1:])
    return [samples[int((calls - 1) * p)] for p in (0.5, 0.95, 0.99, 1)]


def report(name, calls, ask, want):
    assert ask() == want, (name, ask(), want)
    print(name, calls, *timed(calls, ask), sep=",")


def rule(peer, zone):
    """`next` of a daily rule after sixty years, as design/comparisons/next.py."""
    from zoneinfo import ZoneInfo

    zone = zone or None
    where = ZoneInfo(zone or "UTC")
    cursor = datetime(2050, 1, 1, 9, tzinfo=UTC)
    want = datetime(2050, 1, 1 if zone else 2, 9, tzinfo=where)
    name = f"daily rule {zone or 'UTC'},{peer}"
    if peer == "dateutil":
        from dateutil.rrule import DAILY, rrule

        start = datetime(1990, 1, 1, 9, tzinfo=where)
        opened = rrule(DAILY, dtstart=start, cache=False)
        local = cursor.astimezone(where)
        report(name, 101, lambda: opened.after(local), want)
        return
    import occura

    start = "19900101T090000" + ("" if zone else "Z")
    opened = occura.open("rrule-value", "FREQ=DAILY", start=start, zone=zone)
    report(name, 2_001, lambda: opened.next(cursor), want)
    unix, want = int(cursor.timestamp()), int(want.timestamp())
    report(name + " int", 2_001, lambda: opened.next(unix), want)


def cron(peer, zone):
    """`next` of a cron schedule that is open, and with opening it."""
    from zoneinfo import ZoneInfo

    zone = zone or None
    where = ZoneInfo(zone or "UTC")
    cursor = datetime(2050, 1, 1, 9, tzinfo=UTC)
    # 2050-01-01 is a Saturday.
    want = datetime(2050, 1, 3, 9, 30, tzinfo=where)
    text, name = "30 9 * * 1-5", f"cron {zone or 'UTC'},{peer}"
    if peer == "croniter":
        from croniter import croniter

        local = cursor.astimezone(where)
        opened = croniter(text, local)
        ask = lambda: opened.get_next(datetime, start_time=local)
        report(name, 2_001, ask, want)
        ask = lambda: croniter(text, local).get_next(datetime)
        report(name + " with open", 2_001, ask, want)
        return
    import occura

    opened = occura.open("cron-kubernetes", text, zone=zone)
    report(name, 2_001, lambda: opened.next(cursor), want)
    ask = lambda: occura.open("cron-kubernetes", text, zone=zone).next(cursor)
    report(name + " with open", 2_001, ask, want)


def columns(mix, count):
    """The format, text and zone columns of a mix."""
    if mix == "cron":
        text = [
            f"{i % 60} {i // 60 % 24} {i // 1440 % 28 + 1} * *" for i in range(count)
        ]
        return "cron-kubernetes", text, NEW_YORK
    # The mix `distinct` of design/batch.rs.
    first = datetime(1990, 1, 1)
    text, zone = [], []
    for i in range(count):
        start = f"{first + timedelta(seconds=i):%Y%m%dT%H%M%S}"
        where = NEW_YORK if i % 4 > 1 else None
        begin = f"DTSTART;TZID={where}:{start}" if where else f"DTSTART:{start}Z"
        freq = ["DAILY", "WEEKLY;COUNT=5000", "MINUTELY", "DAILY"][i % 4]
        text.append(f"{begin}\nRRULE:FREQ={freq}")
        zone.append(where)
    return "rrule-fragment", text, zone


def memory(name):
    with open("/proc/self/status") as status:
        return next(int(line.split()[1]) for line in status if line.startswith(name))


def batch(mix, mode, threads):
    """One million rows: five calls of `next`, their memory and a check."""
    import occura

    threads = int(threads)
    format, text, zone = columns(mix, ROWS)
    # Set the peak back to the present size.
    with open("/proc/self/clear_refs", "w") as peak:
        peak.write("5")
    before = memory("VmRSS")
    begin = perf_counter_ns()
    source = occura.Rows(format, text, zone=zone)
    if mode == "keep":
        source = source.open()
    opened = perf_counter_ns() - begin
    times = []
    for _ in range(5):
        begin = perf_counter_ns()
        answers = source.next(AFTER, threads=threads)
        times.append(perf_counter_ns() - begin)
    grown = memory("VmHWM") - before
    times = sorted(t / 1e6 for t in times)
    times = [f"{t:.1f}" for t in (times[0], times[2], times[4])]
    print(mix, mode, threads, f"{opened / 1e6:.1f}", *times, grown, sep=",")

    # The single call gives the same, on every 97th row.
    for i in range(0, ROWS, 97):
        where = zone if mix == "cron" else zone[i]
        single = occura.open(format, text[i], zone=where).next(AFTER)
        assert (answers.status[i], answers.unix[i]) == (0, single), text[i]


def loop(mix, peer, count):
    """Open and ask once for each row in a loop, over the first rows."""
    from zoneinfo import ZoneInfo

    import occura

    count = int(count)
    format, text, zone = columns(mix, count)
    zone = [zone] * count if mix == "cron" else zone
    if mix == "rrule":
        # The first of four rows is a plain daily rule in UTC.
        text, zone = text[::4], zone[::4]
    want = list(occura.Rows(format, text, zone=zone).next(AFTER).unix)
    cursor = datetime.fromtimestamp(AFTER, UTC)
    begin = perf_counter_ns()
    if peer == "occura":
        got = [occura.open(format, t, zone=z).next(AFTER) for t, z in zip(text, zone)]
    elif peer == "croniter":
        from croniter import croniter

        cursor = cursor.astimezone(ZoneInfo(NEW_YORK))
        got = [int(croniter(t, cursor).get_next(float)) for t in text]
    else:
        from dateutil.rrule import rrulestr

        got = [int(rrulestr(t).after(cursor).timestamp()) for t in text]
    time = perf_counter_ns() - begin
    assert got == want
    print(mix, peer, len(text), f"{time / len(text) / 1e3:.2f}", sep=",")


PLAN = [
    ("query,peer,calls,p50_ns,p95_ns,p99_ns,max_ns", "single.csv", [
        *(("rule", peer, zone) for zone in ("", NEW_YORK) for peer in ("occura", "dateutil")),
        *(("cron", peer, zone) for zone in ("", NEW_YORK) for peer in ("occura", "croniter")),
    ]),
    ("mix,peer,rows,us_per_row", "loop.csv", [
        ("loop", "rrule", "occura", "400000"),
        ("loop", "rrule", "dateutil", "800"),
        ("loop", "cron", "occura", "100000"),
        ("loop", "cron", "croniter", "20000"),
    ]),
    ("mix,mode,threads,open_ms,min_ms,median_ms,max_ms,peak_growth_kib", "batch.csv", [
        ("batch", mix, mode, threads)
        for mix in ("rrule", "cron")
        for mode in ("stream", "keep")
        for threads in ("1", "2", "4")
    ]),
]


def main():
    if len(sys.argv) > 1:
        name, *arguments = sys.argv[1:]
        return globals()[name](*arguments)
    from pathlib import Path

    results = Path(__file__).parent / "results"
    results.mkdir(exist_ok=True)
    for header, file, runs in PLAN:
        lines = [header + "\n"]
        for run in runs:
            command = [sys.executable, __file__, *run]
            lines.append(subprocess.run(command, check=True, text=True, stdout=-1).stdout)
            print(lines[-1], end="", flush=True)
        (results / file).write_text("".join(lines), encoding="utf-8")


if __name__ == "__main__":
    main()
