// libical has mutable iterators. Create and seek one for each query.
#include <assert.h>
#include <libical/ical.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static long ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000L + t.tv_nsec;
}

static int compare(const void *a, const void *b) {
    long x = *(const long *)a, y = *(const long *)b;
    return (x > y) - (x < y);
}

int main(void) {
    struct icalrecurrencetype rule = icalrecurrencetype_from_string("FREQ=DAILY");
    for (int ny = 0; ny <= 1; ny++) {
        const char *name = ny ? "America/New_York" : "UTC";
        icaltimezone *zone = ny ? icaltimezone_get_builtin_timezone(name)
                               : icaltimezone_get_utc_timezone();
        assert(zone);
        icaltimetype seed = icaltime_from_string("19900101T090000");
        seed.zone = zone;
        icaltimetype cursor = icaltime_convert_to_zone(
            icaltime_from_string("20500101T090000Z"), zone);
        long samples[101];
        for (int i = -1; i < 101; i++) {
            long begin = ns();
            icalrecur_iterator *it = icalrecur_iterator_new(rule, seed);
            icaltimetype lower = cursor;
            icaltime_adjust(&lower, 0, 0, 0, 1);
            int ok = icalrecur_iterator_set_start(it, lower);
            icaltimetype hit = icalrecur_iterator_next(it);
            icalrecur_iterator_free(it);
            long elapsed = ns() - begin;
            assert(ok && hit.year == 2050 && hit.month == 1 && hit.day == 2 - ny &&
                   hit.hour == 9 && hit.minute == 0 && hit.second == 0);
            if (i >= 0) samples[i] = elapsed;
        }
        qsort(samples, 101, sizeof(long), compare);
        printf("libical,%s,%ld,%ld,%ld,%ld\n", name, samples[50], samples[95],
               samples[99], samples[100]);
    }
}
