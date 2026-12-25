// What ical4j returns for the inputs of ../inputs, one JSON object for each line
// of standard input. The arguments are the version of ical4j and, for calendar
// files in place of series, "files", or "vendored" for files of which a line may
// hold no text: an error is then its classes, and a row has "first", the place of
// its first component, in place of its UID.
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
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.time.temporal.Temporal;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import net.fortuna.ical4j.data.CalendarBuilder;
import net.fortuna.ical4j.model.Calendar;
import net.fortuna.ical4j.model.Component;
import net.fortuna.ical4j.model.ComponentGroup;
import net.fortuna.ical4j.model.Period;
import net.fortuna.ical4j.model.Property;
import net.fortuna.ical4j.model.component.CalendarComponent;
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
        vendored = arguments.length > 1 && arguments[1].equals("vendored");
        boolean files = vendored || arguments.length > 1 && arguments[1].equals("files");
        BufferedReader input =
                new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream out = new PrintStream(System.out, true, StandardCharsets.UTF_8);
        for (String line; (line = input.readLine()) != null;) {
            String[] columns = line.split("\t");
            String[] window = columns[1].split(" ");
            String result;
            if (files) {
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
