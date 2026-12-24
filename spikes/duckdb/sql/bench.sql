-- DuckDB's side of the measurement, on the rows of src/bin/rows.rs. Set
-- `threads` first. Each line is a query name and its sum, and `.timer` adds
-- the time. The sums have to equal those of `rows time`.
LOAD 'target/occura.duckdb_extension';
SET TimeZone = 'UTC';
CREATE TABLE rows AS FROM read_csv('target/rows.csv', header = true, parallel = false,
    columns = {id: 'BIGINT', format: 'VARCHAR', schedule: 'VARCHAR', zone: 'VARCHAR'});
.mode list
.headers off
.timer on
SELECT 'scan', sum(strlen(format) + strlen(schedule) + coalesce(strlen(zone), 0)) FROM rows;
SELECT 'scan', sum(strlen(format) + strlen(schedule) + coalesce(strlen(zone), 0)) FROM rows;
SELECT 'scan', sum(strlen(format) + strlen(schedule) + coalesce(strlen(zone), 0)) FROM rows;
SELECT 'next control', sum(epoch(occura_next_control(format, schedule, to_timestamp(1800003600), zone := zone).instant)::BIGINT) FROM rows;
SELECT 'next control', sum(epoch(occura_next_control(format, schedule, to_timestamp(1800003600), zone := zone).instant)::BIGINT) FROM rows;
SELECT 'next control', sum(epoch(occura_next_control(format, schedule, to_timestamp(1800003600), zone := zone).instant)::BIGINT) FROM rows;
SELECT 'next', sum(epoch(occura_next(format, schedule, to_timestamp(1800003600), zone := zone).instant)::BIGINT) FROM rows;
SELECT 'next', sum(epoch(occura_next(format, schedule, to_timestamp(1800003600), zone := zone).instant)::BIGINT) FROM rows;
SELECT 'next', sum(epoch(occura_next(format, schedule, to_timestamp(1800003600), zone := zone).instant)::BIGINT) FROM rows;
