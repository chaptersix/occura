-- Every single call in host/conformance.json, its `cases`, through the SQL
-- functions. The calls over many rows in `batches` are not run, nor are those of
-- `previous`, which has no SQL function. The result counts them. Fails on a
-- mismatch, on an unknown call and if a case is missing from the comparison.
LOAD 'target/occura.duckdb_extension';
SET TimeZone = 'UTC';

CREATE TABLE file AS SELECT * FROM read_json('../../host/conformance.json',
    columns = {version: 'INTEGER', tzdb: 'VARCHAR', cases: 'JSON[]'}, maximum_object_size = 100000000);

CREATE TABLE cases AS
SELECT c->>'$.name' AS name,
    c->>'$.open.format' AS format, c->>'$.open.text' AS schedule, c->>'$.open.start' AS dtstart,
    c->>'$.open.zone' AS zone, c->>'$.open.policy' AS policy,
    coalesce(c->>'$.query.call', 'open') AS call,
    -- A batch has no call that only opens. Any query reports the failure.
    coalesce(c->>'$.query.after', '0')::BIGINT AS after,
    (c->>'$.query.at')::BIGINT AS at_, (c->>'$.query.start')::BIGINT AS start_,
    (c->>'$.query.end')::BIGINT AS end_, (c->>'$.query.last')::BIGINT AS last_,
    coalesce(c->>'$.query.max_items', '1')::UINTEGER AS max_items,
    coalesce(c->>'$.query.effort', '100000')::UINTEGER AS effort,
    -- The names in the order of the codes in docs/host.md.
    ['ok', 'known-empty', 'exhausted', 'invalid', 'unsupported', 'missing-zone', 'out-of-range',
     'input-limit', 'budget-exceeded', 'unsynchronized', 'missing-time', 'repeated-time',
     'not-attempted'][(c->>'$.expect.status')::INTEGER + 1] AS status,
    (c->>'$.expect.reason')::UINTEGER AS reason,
    c->'$.expect.value' AS value
FROM (SELECT unnest(cases) AS c FROM file)
WHERE c->>'$.query.call' IS DISTINCT FROM 'previous';

-- `next` answers itself and `open`. A window answers the others: `matches` is
-- the window of one second, and `resume` starts it after the cursor.
CREATE TABLE answers AS
SELECT *, CASE WHEN call IN ('next', 'open') THEN
        occura_next(format, schedule, to_timestamp(after), zone := zone, dtstart := dtstart,
            policy := policy, effort := effort) END AS n,
    CASE WHEN call IN ('between', 'matches', 'resume') THEN
        occura_due(format, schedule,
            to_timestamp(CASE call WHEN 'matches' THEN at_ WHEN 'resume' THEN last_ + 1 ELSE start_ END),
            to_timestamp(CASE call WHEN 'matches' THEN at_ + 1 ELSE end_ END),
            zone := zone, dtstart := dtstart, policy := policy, effort := effort, max_items := max_items) END AS d
FROM cases;

CREATE TABLE compared AS
SELECT name, call, n, d, status, reason, value,
    coalesce(n.status, d.status) IS NOT DISTINCT FROM status
    AND (reason IS NULL OR coalesce(n.reason, d.reason) = reason)
    AND CASE WHEN status <> 'ok' THEN n.instant IS NULL AND d.items IS NULL ELSE CASE call
        WHEN 'next' THEN epoch(n.instant)::BIGINT = value::BIGINT
        WHEN 'matches' THEN (len(d.items) = 1) = value::BOOLEAN
        WHEN 'between' THEN true WHEN 'resume' THEN true ELSE false END
        AND (call NOT IN ('between', 'resume') OR (
            list_transform(d.items, lambda t: epoch(t)::BIGINT) = (value->'$.items')::BIGINT[]
            AND CASE WHEN d.more THEN epoch(d.items[-1])::BIGINT END
                IS NOT DISTINCT FROM (value->>'$.more')::BIGINT)) END AS same
FROM answers;

SELECT name, call, n, d, status, reason, value FROM compared WHERE same IS NOT true;
SELECT call, count(*) AS cases, count(*) FILTER (same) AS same FROM compared GROUP BY call ORDER BY call;
SELECT CASE WHEN version <> 1 THEN error('unknown version of the file')
    WHEN len(cases) - previous <> (SELECT count(*) FROM compared WHERE same) THEN error('some cases do not match')
    ELSE format('all {} cases match, {} of previous not run, tzdb {}', len(cases) - previous, previous, tzdb) END AS result
FROM (SELECT *, len(list_filter(cases, lambda c: c->>'$.query.call' = 'previous')) AS previous FROM file);
