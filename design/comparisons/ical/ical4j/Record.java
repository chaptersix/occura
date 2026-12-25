// What ical4j returns for the inputs of ../inputs, one JSON object for each line
// of standard input. The argument is the version of ical4j.
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.io.StringReader;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.time.temporal.Temporal;
import java.util.ArrayList;
import java.util.List;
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
        String message = thrown.getClass().getName() + ": " + thrown.getMessage();
        return "\"status\":\"" + status + "\",\"error\":" + quoted(message);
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
            List<String> found = new ArrayList<>();
            boolean more = false;
            for (Period<Temporal> period : group.<Temporal>calculateRecurrenceSet(window)) {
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
            return "\"status\":\"answered\",\"occurrences\":[" + String.join(",", found)
                    + "],\"more\":" + more;
        } catch (Exception | OutOfMemoryError | StackOverflowError thrown) {
            return error("failed", thrown);
        }
    }

    public static void main(String[] arguments) throws Exception {
        String version = arguments[0];
        BufferedReader input =
                new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream out = new PrintStream(System.out, true, StandardCharsets.UTF_8);
        for (String line; (line = input.readLine()) != null;) {
            String[] columns = line.split("\t");
            String[] window = columns[1].split(" ");
            String result;
            if (columns[2].equals("-")) {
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
