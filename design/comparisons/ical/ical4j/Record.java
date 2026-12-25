// What ical4j returns for the inputs of ../inputs, one JSON object for each line
// of standard input. The arguments are the version of ical4j and, for calendar
// files in place of series, "files", "zones" for files whose own zones are
// recorded too, or "vendored" for files of which a line may hold no text: an
// error is then its classes, and a row has "first", the place of its first
// component, in place of its UID. "zones-vendored" is both.
import java.io.BufferedReader;
import java.io.ByteArrayInputStream;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.io.StringReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.ZoneId;
import java.time.ZoneOffset;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.time.temporal.Temporal;
import java.time.zone.ZoneRules;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import net.fortuna.ical4j.data.CalendarBuilder;
import net.fortuna.ical4j.model.Calendar;
import net.fortuna.ical4j.model.Component;
import net.fortuna.ical4j.model.ComponentContainer;
import net.fortuna.ical4j.model.ComponentGroup;
import net.fortuna.ical4j.model.Parameter;
import net.fortuna.ical4j.model.Period;
import net.fortuna.ical4j.model.Property;
import net.fortuna.ical4j.model.TimeZoneRegistry;
import net.fortuna.ical4j.model.component.CalendarComponent;
import net.fortuna.ical4j.model.parameter.TzId;
import net.fortuna.ical4j.model.property.RecurrenceId;
import net.fortuna.ical4j.model.property.Uid;

class Record {
    // The most occurrences that a line holds.
    static final int MOST = 100;
    static final DateTimeFormatter DATE_TIME = DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss");

    static String shown(Temporal time) {
        if (time == null) {
            return "null";
        }
        if (time instanceof LocalDate date) {
            return "\"" + DateTimeFormatter.BASIC_ISO_DATE.format(date) + "\"";
        }
        if (time instanceof LocalDateTime local) {
            return "\"" + DATE_TIME.format(local) + "\"";
        }
        return "\"" + DATE_TIME.format(Instant.from(time).atOffset(ZoneOffset.UTC)) + "Z\"";
    }

    static String quoted(String message) {
        StringBuilder out = new StringBuilder("\"");
        for (char c : message.toCharArray()) {
            if (c == '"' || c == '\\') {
                out.append('\\').append(c);
            } else {
                out.append(c < 0x20 ? ' ' : c);
            }
        }
        return out.append('"').toString();
    }

    static String error(String status, Throwable thrown) {
        // What an exhausted heap says depends on where it ran out.
        String message = thrown instanceof OutOfMemoryError ? thrown.getClass().getName()
                : thrown.getClass().getName() + ": " + thrown.getMessage();
        if (vendored) {
            // The class and that of its cause, and no message.
            message = thrown.getClass().getName();
            if (thrown.getCause() != null) {
                message += " < " + thrown.getCause().getClass().getName();
            }
        }
        return "\"status\":\"" + status + "\",\"error\":" + quoted(message);
    }

    // The members "occurrences" and "more" of the periods of a series.
    static String occurrences(Iterable<? extends Period<Temporal>> periods) {
        List<String> found = new ArrayList<>();
        boolean more = false;
        for (Period<Temporal> period : periods) {
            if (found.size() == MOST) {
                more = true;
                break;
            }
            // ical4j names the component of an occurrence that an override
            // placed, and no key for any other.
            Temporal key = null;
            if (period.getComponent() != null) {
                key = ((Component) period.getComponent())
                        .<Property>getProperty(Property.RECURRENCE_ID)
                        .map(property -> (Temporal) ((RecurrenceId<?>) property).getDate())
                        .orElse(null);
            }
            found.add("[" + shown(key) + "," + shown(period.getStart()) + ","
                    + shown(period.getEnd()) + "]");
        }
        return "\"occurrences\":[" + String.join(",", found) + "],\"more\":" + more;
    }

    // Set for the vendored files, of which a line holds no text.
    static boolean vendored;

    static String uid(Component component) {
        return component.<Property>getProperty(Property.UID).map(Property::getValue).orElse(null);
    }

    interface Expansion {
        Iterable<? extends Period<Temporal>> run() throws Exception;
    }

    // One row: the answer for a series, or what went wrong.
    static String row(String uid, int first, Expansion expansion) {
        String result;
        try {
            result = "\"status\":\"answered\"," + occurrences(expansion.run());
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            result = error("failed", thrown);
        }
        String name = vendored ? "\"first\":" + first
                : "\"uid\":" + (uid == null ? "null" : quoted(uid));
        return "{\"object\":0," + name + "," + result + "}";
    }

    // The members of the answer for a calendar file: the series of every UID,
    // then every component without one. The builder returns one calendar.
    static String file(long from, long to, byte[] octets) {
        Calendar calendar;
        try {
            calendar = new CalendarBuilder().build(new ByteArrayInputStream(octets));
        } catch (Exception | LinkageError | OutOfMemoryError | StackOverflowError thrown) {
            return error("refused", thrown);
        }
        try {
            Period<Instant> window = new Period<>(Instant.ofEpochSecond(from), Instant.ofEpochSecond(to));
            List<CalendarComponent> components = new ArrayList<>();
            for (CalendarComponent component : calendar.<CalendarComponent>getComponents()) {
                if (List.of(Component.VEVENT, Component.VTODO, Component.VJOURNAL)
                        .contains(component.getName())) {
                    components.add(component);
                }
            }
            Set<String> uids = new LinkedHashSet<>();
            for (CalendarComponent component : components) {
                if (uid(component) != null) {
                    uids.add(uid(component));
                }
            }
            List<String> rows = new ArrayList<>();
            for (String uid : uids) {
                int first = 0;
                while (!uid.equals(uid(components.get(first)))) {
                    first++;
                }
                rows.add(row(uid, first, () -> new ComponentGroup<>(components, new Uid(uid))
                        .<Temporal>calculateRecurrenceSet(window)));
            }
            for (int first = 0; first < components.size(); first++) {
                CalendarComponent component = components.get(first);
                if (uid(component) == null) {
                    rows.add(row(null, first, () -> component.<Temporal>calculateRecurrenceSet(window)));
                }
            }
            return "\"status\":\"read\",\"rows\":[" + String.join(",", rows) + "]";
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            return error("failed", thrown);
        }
    }

    // The most changes of offset that a range of a zone holds.
    static final int MOST_CHANGES = 200;
    // The step at which the offset is sampled. Two changes closer than this
    // that undo each other are not seen.
    static final long STEP = 6 * 3600;

    static String offsetOf(Temporal time) {
        return time instanceof ZonedDateTime zoned
                ? Integer.toString(zoned.getOffset().getTotalSeconds()) : "null";
    }

    // The members "occurrences" and "more", each occurrence with the offsets of
    // its start and end.
    static String zonedOccurrences(Iterable<? extends Period<Temporal>> periods) {
        List<String> found = new ArrayList<>();
        boolean more = false;
        for (Period<Temporal> period : periods) {
            if (found.size() == MOST) {
                more = true;
                break;
            }
            Temporal key = null;
            if (period.getComponent() != null) {
                key = ((Component) period.getComponent())
                        .<Property>getProperty(Property.RECURRENCE_ID)
                        .map(property -> (Temporal) ((RecurrenceId<?>) property).getDate())
                        .orElse(null);
            }
            found.add("[" + shown(key) + "," + shown(period.getStart()) + ","
                    + shown(period.getEnd()) + "," + offsetOf(period.getStart()) + ","
                    + offsetOf(period.getEnd()) + "]");
        }
        return "\"occurrences\":[" + String.join(",", found) + "],\"more\":" + more;
    }

    static int offsetAt(ZoneRules rules, long instant) {
        return rules.getOffset(Instant.ofEpochSecond(instant)).getTotalSeconds();
    }

    // The offset at the start of each range and every later change in it, with
    // whether changes are left out.
    static String offsets(ZoneRules rules, long[][] ranges) {
        boolean more = false;
        List<String> all = new ArrayList<>();
        for (long[] range : ranges) {
            long at = range[0];
            int offset = offsetAt(rules, at);
            int first = offset;
            List<String> changes = new ArrayList<>();
            while (at < range[1] - 1) {
                long next = Math.min(at + STEP, range[1] - 1);
                if (offsetAt(rules, next) == offset) {
                    at = next;
                    continue;
                }
                // The first second after `at` with another offset.
                long low = at;
                long high = next;
                while (high - low > 1) {
                    long middle = low + (high - low) / 2;
                    if (offsetAt(rules, middle) == offset) {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                at = high;
                offset = offsetAt(rules, high);
                if (changes.size() == MOST_CHANGES) {
                    more = true;
                    break;
                }
                changes.add("[" + shown(Instant.ofEpochSecond(high)) + "," + offset + "]");
            }
            all.add("[" + first + ",[" + String.join(",", changes) + "]]");
        }
        return "\"offsets\":[" + String.join(",", all) + "],\"more\":" + more;
    }

    // Every TZID that the components name or define, in the order of the file.
    static void tzids(Component component, Set<String> found) {
        for (Property property : component.getProperties()) {
            if (property.getName().equals(Property.TZID)) {
                found.add(property.getValue());
            }
            property.<Parameter>getParameter(Parameter.TZID)
                    .ifPresent(parameter -> found.add(parameter.getValue()));
        }
        if (component instanceof ComponentContainer<?> container) {
            for (Object child : container.getComponents()) {
                tzids((Component) child, found);
            }
        }
    }

    // The zone that the library gives a TZID, as it does for a date of the file.
    static String zone(TimeZoneRegistry registry, String tzid, long[][] ranges) {
        String result;
        try {
            ZoneId id = new TzId(tzid).toZoneId(registry);
            result = "\"status\":\"answered\"," + offsets(id.getRules(), ranges);
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            result = error("failed", thrown);
        }
        return "{\"object\":0,\"tzid\":" + quoted(tzid) + "," + result + "}";
    }

    static String zonedRow(String uid, int first, Expansion expansion) {
        String result;
        try {
            result = "\"status\":\"answered\"," + zonedOccurrences(expansion.run());
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            result = error("failed", thrown);
        }
        String name = vendored ? "\"first\":" + first
                : "\"uid\":" + (uid == null ? "null" : quoted(uid));
        return "{\"object\":0," + name + "," + result + "}";
    }

    // The members of the answer for a file with zones of its own: the rows of
    // `file`, and each TZID with the zone that the library gives it.
    static String zonedFile(long from, long to, long[][] ranges, byte[] octets) {
        CalendarBuilder builder = new CalendarBuilder();
        Calendar calendar;
        try {
            calendar = builder.build(new ByteArrayInputStream(octets));
        } catch (Exception | LinkageError | OutOfMemoryError | StackOverflowError thrown) {
            builder.getRegistry().clear();
            return error("refused", thrown);
        }
        try {
            Period<Instant> window = new Period<>(Instant.ofEpochSecond(from), Instant.ofEpochSecond(to));
            List<CalendarComponent> components = new ArrayList<>();
            Set<String> tzids = new LinkedHashSet<>();
            for (CalendarComponent component : calendar.<CalendarComponent>getComponents()) {
                tzids(component, tzids);
                if (List.of(Component.VEVENT, Component.VTODO, Component.VJOURNAL)
                        .contains(component.getName())) {
                    components.add(component);
                }
            }
            Set<String> uids = new LinkedHashSet<>();
            for (CalendarComponent component : components) {
                if (uid(component) != null) {
                    uids.add(uid(component));
                }
            }
            List<String> rows = new ArrayList<>();
            for (String uid : uids) {
                int first = 0;
                while (!uid.equals(uid(components.get(first)))) {
                    first++;
                }
                rows.add(zonedRow(uid, first, () -> new ComponentGroup<>(components, new Uid(uid))
                        .<Temporal>calculateRecurrenceSet(window)));
            }
            for (int first = 0; first < components.size(); first++) {
                CalendarComponent component = components.get(first);
                if (uid(component) == null) {
                    rows.add(zonedRow(null, first,
                            () -> component.<Temporal>calculateRecurrenceSet(window)));
                }
            }
            List<String> zones = new ArrayList<>();
            for (String tzid : tzids) {
                zones.add(zone(builder.getRegistry(), tzid, ranges));
            }
            return "\"status\":\"read\",\"rows\":[" + String.join(",", rows) + "],\"zones\":["
                    + String.join(",", zones) + "]";
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            return error("failed", thrown);
        } finally {
            // The ids of zones come from a pool of the process. Without this
            // the answer for a file depends on the files before it.
            builder.getRegistry().clear();
        }
    }

    static long[][] ranges(String column) {
        return Arrays.stream(column.split(",")).filter(range -> !range.isEmpty())
                .map(range -> Arrays.stream(range.split(":")).mapToLong(Long::parseLong).toArray())
                .toArray(long[][]::new);
    }

    // The members of the answer: a status and what goes with it.
    static String answer(long from, long to, String text) {
        Calendar calendar;
        try {
            calendar = new CalendarBuilder().build(new StringReader(text));
        } catch (Exception | LinkageError thrown) {
            return error("refused", thrown);
        }
        try {
            Period<Instant> window = new Period<>(Instant.ofEpochSecond(from), Instant.ofEpochSecond(to));
            List<CalendarComponent> events = calendar.getComponents(Component.VEVENT);
            ComponentGroup<CalendarComponent> group =
                    new ComponentGroup<>(events, new Uid("series@example.com"));
            return "\"status\":\"answered\","
                    + occurrences(group.<Temporal>calculateRecurrenceSet(window));
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            return error("failed", thrown);
        }
    }

    public static void main(String[] arguments) throws Exception {
        String version = arguments[0];
        String mode = arguments.length > 1 ? arguments[1] : "";
        vendored = mode.equals("vendored") || mode.equals("zones-vendored");
        boolean files = vendored || mode.equals("files");
        BufferedReader input =
                new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream out = new PrintStream(System.out, true, StandardCharsets.UTF_8);
        for (String line; (line = input.readLine()) != null;) {
            String[] columns = line.split("\t");
            String[] window = columns[1].split(" ");
            String result;
            if (mode.startsWith("zones")) {
                result = zonedFile(Long.parseLong(window[0]), Long.parseLong(window[1]),
                        ranges(columns.length > 3 ? columns[3] : ""),
                        Files.readAllBytes(Path.of(columns[2])));
            } else if (files) {
                // The third column is the path of the file.
                result = file(Long.parseLong(window[0]), Long.parseLong(window[1]),
                        Files.readAllBytes(Path.of(columns[2])));
            } else if (columns[2].equals("-")) {
                result = "\"status\":\"inexpressible\","
                        + "\"error\":\"an attached length is no part of a calendar\"";
            } else {
                result = answer(Long.parseLong(window[0]), Long.parseLong(window[1]),
                        columns[2].replace("\\n", "\r\n"));
            }
            out.print("{\"library\":\"ical4j " + version + "\",\"zone_data\":\"2026e bundled\","
                    + columns[0] + "," + result + "}\n");
        }
    }
}
