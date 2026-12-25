// What libical returns for the inputs of ../inputs, one JSON object for each line
// of standard input. The arguments are the version of libical, the version of
// its zone data and, for calendar files in place of series, "files", "zones" for
// files whose own zones are recorded too, or "vendored" for files of which a
// line may hold no text: a row then has "first", the place of its component, in
// place of its UID. "zones-vendored" is both.
//
// Each question is asked in a process of its own, so that a call that does not
// return or ends the process costs one answer and not the run.
#define _GNU_SOURCE
#include <libical/ical.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

// The most occurrences that a line holds, and the most changes of offset that a
// range of a zone holds.
#define MOST 100
#define MOST_CHANGES 200
// The step at which the offset is sampled. Two changes closer than this that
// undo each other are not seen.
#define STEP (6 * 3600)
// The time that the parser, a walk and a zone each have.
#define SECONDS 10
// The memory that a process may take, as ical4j has its heap bounded.
#define MEMORY (2048UL * 1024 * 1024)

static bool vendored, files, zoned;

static void *checked(void *memory) {
    if (!memory) {
        perror("record");
        exit(1);
    }
    return memory;
}

// A JSON string. A byte that is part of no UTF-8 sequence becomes U+FFFD, and a
// control character a space.
static void quoted(const char *text) {
    const unsigned char *c = (const unsigned char *)text;
    putchar('"');
    while (*c) {
        int more = *c >= 0xc2 && *c < 0xe0 ? 1 : *c >= 0xe0 && *c < 0xf0 ? 2
                 : *c >= 0xf0 && *c < 0xf5 ? 3 : 0;
        int valid = 0;
        while (valid < more && (c[valid + 1] & 0xc0) == 0x80) valid++;
        if (more && valid == more &&
            !(*c == 0xe0 && c[1] < 0xa0) && !(*c == 0xed && c[1] > 0x9f) &&
            !(*c == 0xf0 && c[1] < 0x90) && !(*c == 0xf4 && c[1] > 0x8f)) {
            fwrite(c, 1, more + 1, stdout);
            c += more + 1;
            continue;
        }
        if (*c >= 0x80) {
            fputs("\xef\xbf\xbd", stdout);
        } else if (*c < 0x20) {
            putchar(' ');
        } else {
            if (*c == '"' || *c == '\\') putchar('\\');
            putchar(*c);
        }
        c++;
    }
    putchar('"');
}

// Runs `question` in a process of its own, which prints members of a JSON
// object, and prints them. `empty` follows the members of one that did not end.
static void ask(void (*question)(void *), void *about, int seconds, const char *empty) {
    int ends[2];
    if (fflush(stdout) || pipe(ends)) checked(NULL);
    pid_t child = fork();
    if (child < 0) checked(NULL);
    if (child == 0) {
        dup2(ends[1], STDOUT_FILENO);
        close(ends[0]);
        close(ends[1]);
        alarm(seconds);
        question(about);
        fflush(stdout);
        _exit(0);
    }
    close(ends[1]);
    char *answer = NULL, part[65536];
    size_t length = 0;
    for (ssize_t n; (n = read(ends[0], part, sizeof part)) > 0; length += n) {
        answer = checked(realloc(answer, length + n));
        memcpy(answer + length, part, n);
    }
    close(ends[0]);
    int status;
    if (waitpid(child, &status, 0) != child) checked(NULL);
    if (WIFEXITED(status) && WEXITSTATUS(status) == 0) {
        fwrite(answer, 1, length, stdout);
    } else if (WIFSIGNALED(status) && WTERMSIG(status) == SIGALRM) {
        printf("\"status\":\"stopped\",\"error\":\"no answer within %d s\"%s", seconds, empty);
    } else if (WIFSIGNALED(status)) {
        printf("\"status\":\"failed\",\"error\":\"ended by SIG%s\"%s",
               sigabbrev_np(WTERMSIG(status)), empty);
    } else {
        printf("\"status\":\"failed\",\"error\":\"ended with status %d\"%s",
               WEXITSTATUS(status), empty);
    }
    free(answer);
}

// The error that the library set while it answered, if any.
static void library_error(void) {
    if (icalerrno != ICAL_NO_ERROR) {
        printf(",\"library_error\":");
        quoted(icalerror_strerror(icalerrno));
    }
}

static void shown_time(struct icaltimetype time, bool date, bool floating) {
    printf("\"%04d%02d%02d", time.year, time.month, time.day);
    if (!date) {
        printf("T%02d%02d%02d%s", time.hour, time.minute, time.second, floating ? "" : "Z");
    }
    putchar('"');
}

static void shown(icaltime_t instant, bool date, bool floating) {
    // libical counts a DATE as midnight in UTC, and a time without a zone as UTC.
    shown_time(icaltime_from_timet_with_zone(instant, 0, icaltimezone_get_utc_timezone()),
               date, floating);
}

struct walk {
    icalcomponent *component;
    long long from, to;
    bool date, floating;
    int count;
};

static void found(icalcomponent *component, const struct icaltime_span *span, void *data) {
    struct walk *walk = data;
    (void)component;
    if (walk->count++ >= MOST) return;
    if (walk->count > 1) putchar(',');
    // The library gives no key.
    printf("[null,");
    shown(span->start, walk->date, walk->floating);
    putchar(',');
    shown(span->end, walk->date, walk->floating);
    // Nor the offsets of the start and the end.
    printf(zoned ? ",null,null]" : "]");
}

static void expand(void *about) {
    struct walk *walk = about;
    struct icaltimetype start = icalcomponent_get_dtstart(walk->component);
    if (icaltime_is_null_time(start) &&
        icalcomponent_isa(walk->component) == ICAL_VTODO_COMPONENT) {
        start = icalcomponent_get_due(walk->component);
    }
    walk->date = icaltime_is_date(start);
    walk->floating = !walk->date && !icaltime_is_utc(start) && !start.zone;
    walk->count = 0;
    icalerror_clear_errno();
    icaltimezone *utc = icaltimezone_get_utc_timezone();
    // The status comes first in a line, and is known if this returns.
    printf("\"status\":\"answered\",\"occurrences\":[");
    icalcomponent_foreach_recurrence(walk->component,
                                     icaltime_from_timet_with_zone(walk->from, 0, utc),
                                     icaltime_from_timet_with_zone(walk->to, 0, utc), found, walk);
    printf("],\"more\":%s", walk->count > MOST ? "true" : "false");
    library_error();
}

struct zone {
    icaltimezone *zone;
    const char *ranges;
};

static int offset_at(icaltimezone *zone, long long instant) {
    struct icaltimetype utc =
        icaltime_from_timet_with_zone(instant, 0, icaltimezone_get_utc_timezone());
    return icaltimezone_get_utc_offset_of_utc_time(zone, &utc, NULL);
}

// The offset at the start of each range and every later change in it.
static void offsets(void *about) {
    const struct zone *zone = about;
    icalerror_clear_errno();
    printf("\"status\":\"answered\",");
    if (!zone->zone) {
        printf("\"offsets\":null");
        return;
    }
    bool more = false;
    printf("\"offsets\":[");
    const char *range = zone->ranges;
    for (int i = 0; *range; i++) {
        char *rest;
        long long from = strtoll(range, &rest, 10);
        long long to = strtoll(rest + 1, &rest, 10);
        range = *rest == ',' ? rest + 1 : rest;
        long long at = from;
        int offset = offset_at(zone->zone, at);
        printf("%s[%d,[", i ? "," : "", offset);
        int changes = 0;
        while (at < to - 1) {
            long long next = at + STEP < to - 1 ? at + STEP : to - 1;
            if (offset_at(zone->zone, next) == offset) {
                at = next;
                continue;
            }
            // The first second after `at` with another offset.
            long long low = at, high = next;
            while (high - low > 1) {
                long long middle = low + (high - low) / 2;
                if (offset_at(zone->zone, middle) == offset) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            at = high;
            offset = offset_at(zone->zone, high);
            if (changes == MOST_CHANGES) {
                more = true;
                break;
            }
            printf("%s[", changes++ ? "," : "");
            shown(high, false, false);
            printf(",%d]", offset);
        }
        printf("]]");
    }
    printf("],\"more\":%s", more ? "true" : "false");
    library_error();
}

static bool has_occurrences(icalcomponent *component) {
    icalcomponent_kind kind = icalcomponent_isa(component);
    return kind == ICAL_VEVENT_COMPONENT || kind == ICAL_VTODO_COMPONENT ||
           kind == ICAL_VJOURNAL_COMPONENT;
}

static bool is_override(icalcomponent *component) {
    return icalcomponent_get_first_property(component, ICAL_RECURRENCEID_PROPERTY) != NULL;
}

// The direct children of a component, so that a call of the library that moves
// its iterators does not disturb the walk over them.
static size_t children(icalcomponent *parent, icalcomponent ***out) {
    size_t count = 0;
    *out = NULL;
    for (icalcomponent *c = icalcomponent_get_first_component(parent, ICAL_ANY_COMPONENT); c;
         c = icalcomponent_get_next_component(parent, ICAL_ANY_COMPONENT)) {
        *out = checked(realloc(*out, (count + 1) * sizeof **out));
        (*out)[count++] = c;
    }
    return count;
}

#define NO_MASTER \
    "\"status\":\"inexpressible\",\"error\":" \
    "\"foreach_recurrence expands one component and applies no override\""

// One row for each component without a RECURRENCE-ID, and one for a UID that
// has overrides only.
static void rows(icalcomponent *calendar, int object, long long from, long long to, int *written) {
    icalcomponent **all;
    size_t count = children(calendar, &all);
    int place = -1;
    for (size_t i = 0; i < count; i++) {
        if (!has_occurrences(all[i])) continue;
        place++;
        const char *uid = icalcomponent_get_uid(all[i]);
        bool alone = false;
        if (is_override(all[i])) {
            // The first override of a UID without any other component.
            alone = true;
            for (size_t j = 0; j < count && alone; j++) {
                if (j == i || !has_occurrences(all[j])) continue;
                const char *other = icalcomponent_get_uid(all[j]);
                bool same = uid && other && !strcmp(uid, other);
                if (same && (!is_override(all[j]) || j < i)) alone = false;
            }
            if (!alone) continue;
        }
        printf("%s{\"object\":%d,", (*written)++ ? "," : "", object);
        if (vendored) {
            printf("\"first\":%d,", place);
        } else {
            printf("\"uid\":");
            if (uid) {
                quoted(uid);
            } else {
                printf("null");
            }
            putchar(',');
        }
        if (alone) {
            printf(NO_MASTER);
        } else {
            struct walk walk = {.component = all[i], .from = from, .to = to};
            ask(expand, &walk, SECONDS, ",\"occurrences\":[]");
        }
        putchar('}');
    }
    free(all);
}

struct names {
    char **all;
    size_t count;
};

static void add(struct names *names, const char *name) {
    if (!name) return;
    for (size_t i = 0; i < names->count; i++) {
        if (!strcmp(names->all[i], name)) return;
    }
    names->all = checked(realloc(names->all, (names->count + 1) * sizeof *names->all));
    names->all[names->count++] = checked(strdup(name));
}

// Every TZID that a component names or defines, in the order of the file.
static void tzids(icalcomponent *component, struct names *names) {
    for (icalproperty *p = icalcomponent_get_first_property(component, ICAL_ANY_PROPERTY); p;
         p = icalcomponent_get_next_property(component, ICAL_ANY_PROPERTY)) {
        if (icalproperty_isa(p) == ICAL_TZID_PROPERTY) add(names, icalproperty_get_tzid(p));
        icalparameter *parameter = icalproperty_get_first_parameter(p, ICAL_TZID_PARAMETER);
        if (parameter) add(names, icalparameter_get_tzid(parameter));
    }
    icalcomponent **all;
    size_t count = children(component, &all);
    for (size_t i = 0; i < count; i++) tzids(all[i], names);
    free(all);
}

// Each TZID of an object with the zone that the library gives a date of it: the
// definition in the object, else a built-in zone.
static void zones(icalcomponent *calendar, int object, const char *ranges, int *written) {
    struct names names = {0};
    tzids(calendar, &names);
    for (size_t i = 0; i < names.count; i++) {
        icaltimezone *zone = icalcomponent_get_timezone(calendar, names.all[i]);
        if (!zone) zone = icaltimezone_get_builtin_timezone_from_tzid(names.all[i]);
        if (!zone) zone = icaltimezone_get_builtin_timezone(names.all[i]);
        struct zone about = {zone, ranges};
        printf("%s{\"object\":%d,\"tzid\":", (*written)++ ? "," : "", object);
        quoted(names.all[i]);
        putchar(',');
        ask(offsets, &about, SECONDS, "");
        putchar('}');
    }
}

struct line {
    long long from, to;
    const char *calendar, *ranges;
};

static char *contents(const char *path, size_t *length) {
    FILE *file = checked(fopen(path, "rb"));
    char *all = NULL, part[65536];
    size_t n;
    *length = 0;
    while ((n = fread(part, 1, sizeof part, file)) > 0) {
        all = checked(realloc(all, *length + n + 1));
        memcpy(all + *length, part, n);
        *length += n;
    }
    fclose(file);
    if (!all) all = checked(calloc(1, 1));
    all[*length] = 0;
    return all;
}

// The series of a line: its one component without a RECURRENCE-ID.
static void series(icalcomponent *calendar, const struct line *line) {
    icalcomponent **all;
    size_t count = children(calendar, &all);
    for (size_t i = 0; i < count; i++) {
        if (icalcomponent_isa(all[i]) == ICAL_VEVENT_COMPONENT && !is_override(all[i])) {
            struct walk walk = {.component = all[i], .from = line->from, .to = line->to};
            ask(expand, &walk, SECONDS, ",\"occurrences\":[]");
            free(all);
            return;
        }
    }
    printf(NO_MASTER);
    free(all);
}

static void answer(void *about) {
    const struct line *line = about;
    const char *text = line->calendar;
    bool cut = false;
    if (files) {
        size_t length;
        text = contents(line->calendar, &length);
        // The parser takes a C string.
        cut = strlen(text) != length;
    }
    icalerror_clear_errno();
    icalcomponent *parsed = icalparser_parse_string(text);
    // The parser has the time of this process. The walks have their own.
    alarm(0);
    if (cut) printf("\"cut_at_nul\":true,");
    if (!parsed) {
        printf("\"status\":\"refused\",\"error\":");
        quoted(icalerrno == ICAL_NO_ERROR ? "the parser returned no component"
                                          : icalerror_strerror(icalerrno));
        return;
    }
    int errors = icalcomponent_count_errors(parsed);
    if (errors) printf("\"parse_errors\":%d,", errors);
    if (!files) {
        series(parsed, line);
        return;
    }
    // Several objects are returned inside one component of their own.
    icalcomponent **objects = NULL;
    size_t count = 1;
    if (icalcomponent_isa(parsed) == ICAL_XROOT_COMPONENT) {
        count = children(parsed, &objects);
    } else {
        objects = checked(malloc(sizeof *objects));
        objects[0] = parsed;
    }
    int written = 0;
    printf("\"status\":\"read\",\"rows\":[");
    for (size_t i = 0; i < count; i++) {
        rows(objects[i], (int)i, line->from, line->to, &written);
    }
    putchar(']');
    if (zoned) {
        written = 0;
        printf(",\"zones\":[");
        for (size_t i = 0; i < count; i++) {
            zones(objects[i], (int)i, line->ranges, &written);
        }
        putchar(']');
    }
}

// The lines of a series, with CRLF for the two characters `\n` of the input.
static char *unescaped(const char *text) {
    char *out = checked(malloc(strlen(text) + 1)), *to = out;
    for (; *text; text++) {
        if (text[0] == '\\' && text[1] == 'n') {
            *to++ = '\r';
            *to++ = '\n';
            text++;
        } else {
            *to++ = *text;
        }
    }
    *to = 0;
    return out;
}

int main(int count, char **arguments) {
    if (count < 3) return 2;
    const char *mode = count > 3 ? arguments[3] : "";
    vendored = !strcmp(mode, "vendored") || !strcmp(mode, "zones-vendored");
    zoned = !strcmp(mode, "zones") || !strcmp(mode, "zones-vendored");
    files = zoned || vendored || !strcmp(mode, "files");
    struct rlimit memory = {MEMORY, MEMORY}, core = {0, 0};
    if (setrlimit(RLIMIT_AS, &memory) || setrlimit(RLIMIT_CORE, &core)) checked(NULL);
    icalerror_set_errors_are_fatal(false);
    fprintf(stderr, "libical %s, tzdb %s built in\n", arguments[1], arguments[2]);
    char *line = NULL;
    size_t size = 0;
    while (getline(&line, &size, stdin) > 0) {
        line[strcspn(line, "\n")] = 0;
        char *rest = line;
        const char *head = strsep(&rest, "\t");
        const char *window = strsep(&rest, "\t");
        const char *calendar = strsep(&rest, "\t");
        const char *ranges = rest ? strsep(&rest, "\t") : "";
        if (!head || !window || !calendar) return 2;
        struct line about = {.calendar = calendar, .ranges = ranges};
        if (sscanf(window, "%lld %lld", &about.from, &about.to) != 2) return 2;
        printf("{\"library\":\"libical %s\",\"zone_data\":\"%s built in\",%s,",
               arguments[1], arguments[2], head);
        if (!files && !strcmp(calendar, "-")) {
            printf("\"status\":\"inexpressible\","
                   "\"error\":\"an attached length is no part of a calendar\"");
        } else {
            char *text = files ? NULL : unescaped(calendar);
            if (text) about.calendar = text;
            ask(answer, &about, SECONDS, "");
            free(text);
        }
        printf("}\n");
    }
    return fflush(stdout) ? 1 : 0;
}
