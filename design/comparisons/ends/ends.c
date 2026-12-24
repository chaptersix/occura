// Occurrences that overlap a window, from libical. See the README for the format.
#include <libical/ical.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct list {
    int dates;
    int count;
};

static void show(int dates, icaltime_t time) {
    if (dates) {
        // libical counts a DATE as midnight in UTC.
        struct icaltimetype day =
            icaltime_from_timet_with_zone(time, 1, icaltimezone_get_utc_timezone());
        printf("D%04d%02d%02d", day.year, day.month, day.day);
    } else {
        printf("%lld", (long long)time);
    }
}

static void found(icalcomponent *event, const struct icaltime_span *span, void *data) {
    struct list *list = data;
    (void)event;
    if (list->count++) printf(",");
    show(list->dates, span->start);
    printf(" ");
    show(list->dates, span->end);
}

// The argument is the first line of output.
int main(int count, char **arguments) {
    if (count != 2) return 2;
    static char line[65536], text[131072];
    icaltimezone *utc = icaltimezone_get_utc_timezone();
    icalerror_set_errors_are_fatal(false);
    printf("%s\n", arguments[1]);
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        char *body = strchr(line, '|');
        char *rest;
        icaltime_t a = strtoll(line, &rest, 10), b = strtoll(rest, NULL, 10);
        size_t used = sprintf(text, "BEGIN:VEVENT\r\nUID:1\r\n");
        for (char *c = body + 1; *c; c++) {
            if (c[0] == '\\' && c[1] == 'n') {
                used += sprintf(text + used, "\r\n");
                c++;
            } else {
                text[used++] = *c;
            }
        }
        sprintf(text + used, "\r\nEND:VEVENT\r\n");
        icalcomponent *event = icalparser_parse_string(text);
        if (!event || icalcomponent_count_errors(event)) {
            printf("!Refused\n");
            if (event) icalcomponent_free(event);
            continue;
        }
        struct list list = {icaltime_is_date(icalcomponent_get_dtstart(event)), 0};
        icalcomponent_foreach_recurrence(event, icaltime_from_timet_with_zone(a, 0, utc),
                                         icaltime_from_timet_with_zone(b, 0, utc), found, &list);
        printf("\n");
        icalcomponent_free(event);
    }
}
