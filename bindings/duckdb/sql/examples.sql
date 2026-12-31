-- What a query looks like, and how rows without an answer appear.
LOAD 'target/occura.duckdb_extension';
SET TimeZone = 'UTC';

CREATE TABLE schedules AS FROM (VALUES
    (1, 'a', 'cron-kubernetes', '30 1 * * *', 'America/New_York', NULL),
    (2, 'a', 'rrule-value', 'FREQ=MONTHLY;BYDAY=-1FR', 'Europe/London', '20250131T090000'),
    (3, 'b', 'cron-kubernetes', '0 25 * * *', NULL, NULL),
    (4, 'b', 'cron-kubernetes', '0 9 * * *', 'Mars/Base', NULL),
    (5, 'b', 'rrule-value', 'FREQ=DAILY;COUNT=2', NULL, '20250101T000000Z'),
    (6, 'b', NULL, '0 9 * * *', NULL, NULL)
) t(id, calendar, format, schedule, zone, dtstart);

.print One row each, with a status. 1762061400 is the first 01:30 of 2025-11-02 in New York.
SELECT id, unnest(occura_next(format, schedule, to_timestamp(1762061400), zone := zone, dtstart := dtstart))
FROM schedules ORDER BY id;

.print The next occurrence of each calendar, and how many rows have none
SELECT calendar, min(n.instant) AS next, count(*) FILTER (n.status IS DISTINCT FROM 'ok') AS without
FROM (SELECT calendar, occura_next(format, schedule, to_timestamp(1762061400), zone := zone, dtstart := dtstart) AS n
      FROM schedules) GROUP BY calendar ORDER BY calendar;

.print A window over a table of schedules
SELECT id, unnest(d.items) AS instant
FROM (SELECT id, occura_due(format, schedule, TIMESTAMPTZ '2025-11-01', TIMESTAMPTZ '2025-11-04', zone := zone, dtstart := dtstart) AS d
      FROM schedules) ORDER BY id, instant;

.print An effort limit and a page limit
SELECT occura_next('cron-kubernetes', '0 9 * * *', TIMESTAMPTZ '2025-01-01', effort := 0::UINTEGER) AS no_effort;
SELECT occura_due('cron-kubernetes', '0 9 * * *', TIMESTAMPTZ '2025-01-01', TIMESTAMPTZ '2026-01-01', max_items := 2::UINTEGER) AS two_items;

.print One schedule as a table
SELECT count(*), min(instant), max(instant)
FROM occura_between('cron-kubernetes', '* * * * *', TIMESTAMPTZ '2025-01-01', TIMESTAMPTZ '2025-02-01');

.print The occurrences that overlap a window, each with its key, start and end
SELECT unnest(occura_spans('cron-kubernetes', '0 9 * * *', TIMESTAMPTZ '2025-01-01 09:30', TIMESTAMPTZ '2025-01-02', length := 'PT1H').items, recursive := true);

.print The events of a calendar file, from read_blob for a file on disk
SELECT unnest(e, max_depth := 1) FROM (SELECT unnest(occura_calendar(
    encode('BEGIN:VCALENDAR' || chr(13) || chr(10) || 'VERSION:2.0' || chr(13) || chr(10) || 'BEGIN:VEVENT' || chr(13) || chr(10) ||
        'UID:a@example.com' || chr(13) || chr(10) || 'DTSTART:20250103T160000Z' || chr(13) || chr(10) || 'DURATION:PT1H' || chr(13) || chr(10) ||
        'RRULE:FREQ=WEEKLY;COUNT=2' || chr(13) || chr(10) || 'END:VEVENT' || chr(13) || chr(10) || 'END:VCALENDAR' || chr(13) || chr(10)),
    TIMESTAMPTZ '2025-01-01', TIMESTAMPTZ '2025-02-01').events) AS e);
