-- The window of bench.sql: one day, at most two items per row.
.mode list
.headers off
.timer on
SELECT 'due control', sum(epoch(i)::BIGINT) FROM (SELECT unnest(occura_due_control(format, schedule, to_timestamp(1800003600), to_timestamp(1800090000), zone := zone, max_items := 2::UINTEGER).items) AS i FROM rows);
SELECT 'due control', sum(epoch(i)::BIGINT) FROM (SELECT unnest(occura_due_control(format, schedule, to_timestamp(1800003600), to_timestamp(1800090000), zone := zone, max_items := 2::UINTEGER).items) AS i FROM rows);
SELECT 'due control', sum(epoch(i)::BIGINT) FROM (SELECT unnest(occura_due_control(format, schedule, to_timestamp(1800003600), to_timestamp(1800090000), zone := zone, max_items := 2::UINTEGER).items) AS i FROM rows);
SELECT 'due', sum(epoch(i)::BIGINT) FROM (SELECT unnest(occura_due(format, schedule, to_timestamp(1800003600), to_timestamp(1800090000), zone := zone, max_items := 2::UINTEGER).items) AS i FROM rows);
SELECT 'due', sum(epoch(i)::BIGINT) FROM (SELECT unnest(occura_due(format, schedule, to_timestamp(1800003600), to_timestamp(1800090000), zone := zone, max_items := 2::UINTEGER).items) AS i FROM rows);
SELECT 'due', sum(epoch(i)::BIGINT) FROM (SELECT unnest(occura_due(format, schedule, to_timestamp(1800003600), to_timestamp(1800090000), zone := zone, max_items := 2::UINTEGER).items) AS i FROM rows);
