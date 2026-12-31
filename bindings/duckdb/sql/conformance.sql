-- host/conformance.json through the SQL functions: its single calls (`cases`
-- and `spans`) and its calendar files (`calendars`). Not run, and counted in the
-- results, are the calls that SQL has no function for (`previous`,
-- `resume_overlapping`, `end_of`), the calendar calls of `earliest` and `least`,
-- those with a cursor for each row and those that stop at the limit of a call.
-- `batches` are not run. Fails on a mismatch and on an unknown call.
LOAD 'target/occura.duckdb_extension';
SET TimeZone = 'UTC';

CREATE TABLE file AS SELECT * FROM read_json('../../host/conformance.json',
    columns = {version: 'INTEGER', tzdb: 'VARCHAR', cases: 'JSON[]', spans: 'JSON[]', calendars: 'JSON[]'},
    maximum_object_size = 100000000);

-- The names in the order of the codes in docs/host.md.
CREATE MACRO status_name(code) AS
    ['ok', 'known-empty', 'exhausted', 'invalid', 'unsupported', 'missing-zone', 'out-of-range',
     'input-limit', 'budget-exceeded', 'unsynchronized', 'missing-time', 'repeated-time',
     'not-attempted'][code::INTEGER + 1];
CREATE MACRO seconds(t) AS epoch(t)::BIGINT;
CREATE MACRO starts(l) AS list_transform(l, lambda t: seconds(t));
CREATE MACRO triples(l) AS list_transform(l, lambda s: [seconds(s.key), seconds(s.start), seconds(s."end")]);

CREATE TABLE cases AS
SELECT c->>'$.name' AS name,
    c->>'$.open.format' AS format, c->>'$.open.text' AS schedule, c->>'$.open.start' AS dtstart,
    c->>'$.open.zone' AS zone, c->>'$.open.policy' AS policy, c->>'$.open.length' AS length,
    coalesce(c->>'$.query.call', 'open') AS call,
    -- A batch has no call that only opens. Any query reports the failure.
    coalesce(c->>'$.query.after', '0')::BIGINT AS after,
    (c->>'$.query.at')::BIGINT AS at_, (c->>'$.query.start')::BIGINT AS start_,
    (c->>'$.query.end')::BIGINT AS end_, (c->>'$.query.last')::BIGINT AS last_,
    coalesce(c->>'$.query.max_items', '1')::UINTEGER AS max_items,
    coalesce(c->>'$.query.effort', '100000')::UINTEGER AS effort,
    status_name(c->>'$.expect.status') AS status,
    (c->>'$.expect.reason')::UINTEGER AS reason,
    c->'$.expect.value' AS value
FROM (SELECT unnest(list_concat(cases, spans)) AS c FROM file);

CREATE TABLE run AS FROM cases
WHERE call NOT IN ('previous', 'resume_overlapping', 'end_of');

-- `next` answers itself and `open`. A window answers the others: `matches` is
-- the window of one second, and `resume` starts it after the cursor.
CREATE TABLE answers AS
SELECT *, CASE WHEN call IN ('next', 'open') THEN
        occura_next(format, schedule, to_timestamp(after), zone := zone, dtstart := dtstart,
            policy := policy, length := length, effort := effort) END AS n,
    CASE WHEN call IN ('between', 'matches', 'resume') THEN
        occura_due(format, schedule,
            to_timestamp(CASE call WHEN 'matches' THEN at_ WHEN 'resume' THEN last_ + 1 ELSE start_ END),
            to_timestamp(CASE call WHEN 'matches' THEN at_ + 1 ELSE end_ END),
            zone := zone, dtstart := dtstart, policy := policy, length := length, effort := effort,
            max_items := max_items) END AS d,
    CASE WHEN call = 'overlapping' THEN
        occura_spans(format, schedule, to_timestamp(start_), to_timestamp(end_), zone := zone,
            dtstart := dtstart, policy := policy, length := length, effort := effort,
            max_items := max_items) END AS s
FROM run;

CREATE TABLE compared AS
SELECT name, call, n, d, s, status, reason, value,
    coalesce(n.status, d.status, s.status) IS NOT DISTINCT FROM status
    AND (reason IS NULL OR coalesce(n.reason, d.reason, s.reason) = reason)
    AND CASE WHEN status <> 'ok' THEN n.instant IS NULL AND d.items IS NULL AND s.items IS NULL ELSE CASE call
        WHEN 'next' THEN seconds(n.instant) = TRY_CAST(value AS BIGINT)
        WHEN 'matches' THEN (len(d.items) = 1) = TRY_CAST(value AS BOOLEAN)
        WHEN 'between' THEN true WHEN 'resume' THEN true WHEN 'overlapping' THEN true ELSE false END
        AND (call NOT IN ('between', 'resume') OR (
            starts(d.items) = TRY_CAST(value->'$.items' AS BIGINT[])
            AND CASE WHEN d.more THEN seconds(d.items[-1]) END IS NOT DISTINCT FROM TRY_CAST(value->>'$.more' AS BIGINT)))
        AND (call <> 'overlapping' OR (
            triples(s.items) = TRY_CAST(value->'$.items' AS BIGINT[][])
            AND CASE WHEN s.more THEN [seconds(s.items[-1].start), seconds(s.items[-1].key)] END
                IS NOT DISTINCT FROM TRY_CAST(value->'$.more' AS BIGINT[]))) END AS same
FROM answers;

SELECT name, call, n, d, s, status, reason, value FROM compared WHERE same IS NOT true;
SELECT call, count(*) AS cases, count(*) FILTER (same) AS same FROM compared GROUP BY call ORDER BY call;
SELECT CASE WHEN version <> 1 THEN error('unknown version of the file')
    WHEN (SELECT count(*) FROM run) <> (SELECT count(*) FROM compared WHERE same) THEN error('some cases do not match')
    ELSE format('all {} single calls match, {} not run, tzdb {}', (SELECT count(*) FROM run),
        (SELECT count(*) FROM cases) - (SELECT count(*) FROM run), tzdb) END AS result
FROM file;

-- Calendar files.
CREATE TABLE calendars AS
SELECT c->>'$.name' AS name,
    coalesce(encode(c->>'$.open.text'), unhex(c->>'$.open.octets')) AS content,
    c->>'$.open.zone' AS zone, c->>'$.open.policy' AS policy, c->>'$.open.zones' AS zones,
    c->'$.expect' AS expect, coalesce((c->'$.calls')::JSON[], []) AS calls
FROM (SELECT unnest(calendars) AS c FROM file);

-- Each file as it opens: its rows, or its fault.
CREATE TABLE opened AS
SELECT *, occura_calendar_next(content, to_timestamp(0), zone := zone, policy := policy, zones := zones) AS got
FROM calendars;

CREATE TABLE files AS
SELECT name, got, expect,
    got.status = status_name(expect->>'$.status')
    AND (expect->>'$.reason' IS NULL OR got.reason = (expect->>'$.reason')::UINTEGER)
    AND got.line IS NOT DISTINCT FROM (expect->>'$.line')::UBIGINT
    AND CASE WHEN got.status <> 'ok' THEN got.events IS NULL ELSE
        len(got.events) = len((expect->'$.rows')::JSON[])
        AND coalesce(list_bool_and(list_transform(got.events, lambda e, i:
            e.kind = ((expect->'$.rows')::JSON[])[i]->>'$.type'
            AND e.uid IS NOT DISTINCT FROM ((expect->'$.rows')::JSON[])[i]->>'$.uid'
            AND e.method IS NOT DISTINCT FROM ((expect->'$.rows')::JSON[])[i]->>'$.method'
            AND e.line = (((expect->'$.rows')::JSON[])[i]->>'$.line')::UBIGINT
            AND e.fault_line IS NOT DISTINCT FROM (((expect->'$.rows')::JSON[])[i]->>'$.fault_line')::UBIGINT
            -- A row that did not open has its status in every call.
            AND (((expect->'$.rows')::JSON[])[i]->>'$.status' = '0'
                OR e.status = status_name(((expect->'$.rows')::JSON[])[i]->>'$.status')))), true) END AS same
FROM opened;

SELECT name, got, expect FROM files WHERE same IS NOT true;

CREATE TABLE calls AS
SELECT name, content, zone, policy, zones, call->'$.expect' AS expect,
    call->>'$.query.call' AS call,
    (call->>'$.query.from')::BIGINT AS from_, (call->>'$.query.to')::BIGINT AS to_,
    call->'$.query.after' AS after,
    (call->>'$.query.start')::BIGINT AS start_, (call->>'$.query.end')::BIGINT AS end_,
    coalesce(call->>'$.query.max_items', '1')::UINTEGER AS max_items,
    (call->>'$.query.row_effort')::UINTEGER AS effort
FROM (SELECT *, unnest(calls) AS call FROM calendars);

CREATE TABLE calls_run AS FROM calls
WHERE call IN ('next', 'due', 'spans') AND expect->>'$.resume' IS NULL AND json_type(after) IS DISTINCT FROM 'ARRAY';

CREATE TABLE calls_answers AS
SELECT *,
    CASE WHEN call = 'next' THEN occura_calendar_next(content, to_timestamp((after->>'$')::BIGINT),
        zone := zone, policy := policy, zones := zones, effort := effort) END AS n,
    CASE WHEN call = 'due' THEN occura_calendar_due(content, to_timestamp(start_), to_timestamp(end_),
        zone := zone, policy := policy, zones := zones, effort := effort, max_items := max_items) END AS d,
    CASE WHEN call = 'spans' THEN occura_calendar(content, to_timestamp(start_), to_timestamp(end_),
        zone := zone, policy := policy, zones := zones, effort := effort, max_items := max_items) END AS s
FROM calls_run;

CREATE TABLE calls_compared AS
SELECT name, call, n, d, s, expect,
    coalesce(list_bool_and(list_transform((expect->'$.rows')::JSON[], lambda want, i:
        coalesce(n.events[from_ + i].status, d.events[from_ + i].status, s.events[from_ + i].status)
            = status_name(want->>'$.status')
        AND (want->>'$.reason' IS NULL
            OR coalesce(n.events[from_ + i].reason, d.events[from_ + i].reason, s.events[from_ + i].reason)
                = (want->>'$.reason')::UINTEGER)
        AND (want->>'$.status' <> '0' OR CASE call
            WHEN 'next' THEN seconds(n.events[from_ + i].instant) = TRY_CAST(want->>'$.value' AS BIGINT)
            WHEN 'due' THEN starts(d.events[from_ + i].items) = TRY_CAST(want->'$.value.items' AS BIGINT[])
                AND CASE WHEN d.events[from_ + i].more THEN seconds(d.events[from_ + i].items[-1]) END
                    IS NOT DISTINCT FROM TRY_CAST(want->>'$.value.more' AS BIGINT)
            ELSE triples(s.events[from_ + i].items) = TRY_CAST(want->'$.value.items' AS BIGINT[][])
                AND CASE WHEN s.events[from_ + i].more THEN
                        [seconds(s.events[from_ + i].items[-1].start), seconds(s.events[from_ + i].items[-1].key)] END
                    IS NOT DISTINCT FROM TRY_CAST(want->'$.value.more' AS BIGINT[]) END))), true) AS same
FROM calls_answers;

SELECT name, call, n, d, s, expect FROM calls_compared WHERE same IS NOT true;
SELECT call, count(*) AS cases, count(*) FILTER (same) AS same FROM calls_compared GROUP BY call ORDER BY call;
SELECT CASE
    WHEN (SELECT count(*) FROM calendars) <> (SELECT count(*) FROM files WHERE same) THEN error('some files do not match')
    WHEN (SELECT count(*) FROM calls_run) <> (SELECT count(*) FROM calls_compared WHERE same) THEN error('some calls do not match')
    ELSE format('all {} calendar files and {} of their calls match, {} calls not run',
        (SELECT count(*) FROM calendars), (SELECT count(*) FROM calls_run),
        (SELECT count(*) FROM calls) - (SELECT count(*) FROM calls_run)) END AS result;
