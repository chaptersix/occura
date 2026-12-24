"""Occurrences that overlap a window, from recurring-ical-events.

One case per line of standard input: START STOP|LINES, with `\\n` between the
lines of the event. One line of output for each: start and end of each
occurrence in Unix seconds, or as dates after a D. The first line of output
names the versions.
"""
import sys
from datetime import datetime, timezone
from importlib.metadata import version

import icalendar
import recurring_ical_events
import zoneinfo


def shown(time):
    if isinstance(time, datetime):
        return str(int(time.timestamp()))
    return time.strftime("D%Y%m%d")


zoneinfo.reset_tzpath(to=())  # the pinned tzdata package, not the system's
packages = ("recurring-ical-events", "icalendar", "python-dateutil", "tzdata")
print(*(f"{name} {version(name)}" for name in packages), sep=", ")
for case in sys.stdin:
    window, body = case.rstrip("\n").split("|")
    a, b = (datetime.fromtimestamp(int(t), timezone.utc) for t in window.split())
    lines = body.split("\\n")
    text = ["BEGIN:VCALENDAR", "BEGIN:VEVENT", "UID:1", *lines, "END:VEVENT", "END:VCALENDAR"]
    try:
        calendar = icalendar.Calendar.from_ical("\r\n".join(text) + "\r\n")
        found = recurring_ical_events.of(calendar).between(a, b)
        pairs = sorted((shown(event.start), shown(event.end)) for event in found)
        print(",".join(" ".join(pair) for pair in pairs))
    except Exception as error:
        print("!" + type(error).__name__)
