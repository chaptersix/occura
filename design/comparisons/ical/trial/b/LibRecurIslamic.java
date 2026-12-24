import org.dmfs.rfc5545.*; import org.dmfs.rfc5545.recur.*; import org.dmfs.rfc5545.calendarmetrics.*;
public class LibRecurIslamic { public static void main(String[] a) throws Exception {
 for(String r:new String[]{"RSCALE=ISLAMIC-CIVIL;FREQ=YEARLY;COUNT=4","RSCALE=ISLAMIC-CIVIL;FREQ=YEARLY"}) { var x=new RecurrenceRule(r,RecurrenceRule.RfcMode.RFC5545_LAX); System.out.println("parsed="+x);
  var it=x.iterator(DateTime.parse("20130805")); for(int i=0;i<4&&it.hasNext();i++){ var d=it.nextDateTime(); System.out.print(d+" / "+java.time.Instant.ofEpochMilli(d.getTimestamp())+"  "); } System.out.println(); } } }
