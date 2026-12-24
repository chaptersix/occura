// Occurrences that overlap a window, from ical4j. See ends.py for the format.
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.StringReader;
import java.time.Instant;
import java.time.LocalDate;
import java.time.temporal.Temporal;
import java.time.zone.ZoneRulesProvider;
import java.util.ArrayList;
import java.util.List;
import net.fortuna.ical4j.data.CalendarBuilder;
import net.fortuna.ical4j.model.Calendar;
import net.fortuna.ical4j.model.Component;
import net.fortuna.ical4j.model.Period;
import net.fortuna.ical4j.model.component.VEvent;

class Ends {
    static String shown(Temporal time) {
        if (time instanceof LocalDate) {
            return "D" + time.toString().replace("-", "");
        }
        return Long.toString(Instant.from(time).getEpochSecond());
    }

    public static void main(String[] arguments) throws Exception {
        String rules = ZoneRulesProvider.getVersions("America/New_York").lastKey();
        System.out.println("ical4j " + arguments[0] + ", Java " + Runtime.version().feature()
                + ", tzdb " + rules);
        BufferedReader input = new BufferedReader(new InputStreamReader(System.in));
        for (String line; (line = input.readLine()) != null;) {
            String[] parts = line.split("\\|");
            String[] window = parts[0].split(" ");
            String text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//x//EN\r\nBEGIN:VEVENT\r\nUID:1\r\n"
                    + "DTSTAMP:20240101T000000Z\r\n" + parts[1].replace("\\n", "\r\n")
                    + "\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
            try {
                Calendar calendar = new CalendarBuilder().build(new StringReader(text));
                VEvent event = calendar.<VEvent>getComponents(Component.VEVENT).get(0);
                Period<Instant> period = new Period<>(
                        Instant.ofEpochSecond(Long.parseLong(window[0])),
                        Instant.ofEpochSecond(Long.parseLong(window[1])));
                List<String> found = new ArrayList<>();
                for (Period<Temporal> p : event.<Temporal>calculateRecurrenceSet(period)) {
                    found.add(shown(p.getStart()) + " " + shown(p.getEnd()));
                }
                System.out.println(String.join(",", found));
            } catch (Exception error) {
                System.out.println("!" + error.getClass().getSimpleName());
            }
        }
    }
}
