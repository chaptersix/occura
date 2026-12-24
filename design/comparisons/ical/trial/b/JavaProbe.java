import java.io.*; import java.nio.file.*; import java.time.*; import java.time.temporal.*; import java.util.*;
public class JavaProbe {
  static String z(Temporal t){ if(t instanceof LocalDate) return t.toString()+"(date)"; if(t instanceof LocalDateTime) return t+"(floating)"; return Instant.from(t).toString().replaceAll("[-:]",""); }
  static String z(Date d){ return d.toInstant().toString().replaceAll("[-:]",""); }
  static Instant in(String s){ return LocalDateTime.parse(s.substring(0,15), java.time.format.DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss")).toInstant(ZoneOffset.UTC); }
  interface F{ String run() throws Throwable; }
  static void show(String l,F f){ String r; try{ r=f.run(); }catch(Throwable t){ String m=String.valueOf(t.getMessage()); r="THROW "+t.getClass().getName()+": "+m.substring(0,Math.min(160,m.length())).replace('\n',' '); } System.out.println(l+" "+r); }
  public static void main(String[] a) throws Throwable {
    String lib=a[0], file=a[1]; Instant s=in(a[2]), e=in(a[3]); String txt=Files.readString(Path.of(file));
    TimeZone.setDefault(TimeZone.getTimeZone("UTC"));
    switch(lib){ case "ical4j": ical4j(txt,s,e); break; case "biweekly": biweekly(txt,s,e); break; case "librecur": librecur(txt,s,e); break; case "google": google(txt,s,e); }
  }
  static <T> void lim(List<String> o,String x){ if(o.size()<12) o.add(x); }
  static void ical4j(String txt,Instant s,Instant e) throws Throwable {
    net.fortuna.ical4j.model.Calendar[] c=new net.fortuna.ical4j.model.Calendar[1];
    try{ c[0]=new net.fortuna.ical4j.data.CalendarBuilder().build(new StringReader(txt)); }catch(Throwable t){ String m=String.valueOf(t.getMessage()); System.out.println("PARSE-FAIL "+t.getClass().getName()+": "+m.substring(0,Math.min(160,m.length()))); return; }
    var per=new net.fortuna.ical4j.model.Period<Temporal>(s,e);
    show("group:",()->{ var comps=c[0].getComponents(); if(comps.isEmpty()) return "no components";
      var g=new net.fortuna.ical4j.model.ComponentGroup<>((List)c[0].getComponents(), new net.fortuna.ical4j.model.property.Uid("u1@example.com"));
      List<String> o=new ArrayList<>(); List<?> l=g.calculateRecurrenceSet(per); for(Object x:l){ var p=(net.fortuna.ical4j.model.Period<?>)x; lim(o, z(p.getStart())+"/"+z(p.getEnd())+"["+ (p.getComponent()==null?"-":((net.fortuna.ical4j.model.Component)p.getComponent()).getProperty("SUMMARY").map(q->((net.fortuna.ical4j.model.Property)q).getValue()).orElse("?")) +"]"); } return String.join(" ",o)+" ("+l.size()+")"; });
    show("freebusy:",()->{ var req=new net.fortuna.ical4j.model.component.VFreeBusy(s,e); var comps=new ArrayList<net.fortuna.ical4j.model.component.CalendarComponent>(c[0].getComponents("VEVENT")); var fb=new net.fortuna.ical4j.model.component.VFreeBusy(req,comps); StringBuilder b=new StringBuilder(); fb.getProperties("FREEBUSY").forEach(p->b.append(p.toString().trim()).append(' ')); return b.length()>900?b.substring(0,900)+"...":b.toString(); });
  }
  static void biweekly(String txt,Instant s,Instant e) throws Throwable {
    biweekly.ICalendar c=biweekly.Biweekly.parse(txt).first(); if(c==null){ System.out.println("PARSE-FAIL null"); return; }
    show("perevent:",()->{ List<String> o=new ArrayList<>(); if(c.getEvents().isEmpty()) return "no events"; for(var ev:c.getEvents()){ var ds=ev.getDateStart(); TimeZone tz=c.getTimezoneInfo().getTimezone(ds)==null? TimeZone.getTimeZone("UTC") : c.getTimezoneInfo().getTimezone(ds).getTimeZone(); var it=ev.getDateIterator(tz); int n=0; it.advanceTo(Date.from(s)); while(it.hasNext()&&n<12){ Date d=it.next(); if(!d.toInstant().isBefore(e)) break; o.add(z(d)); n++; } o.add("["+ev.getSummary().getValue()+", tz="+tz.getID()+(ev.getDateEnd()!=null?", rawDTEND="+z(ev.getDateEnd().getValue()):"")+(ev.getDuration()!=null?", rawDUR="+ev.getDuration().getValue():"")+"]"); } return String.join(" ",o); });
  }
  static Map<String,List<String[]>> props(String txt){ Map<String,List<String[]>> m=new HashMap<>(); String ev=txt.substring(txt.indexOf("BEGIN:VEVENT"), txt.contains("END:VEVENT")?txt.indexOf("END:VEVENT"):txt.length()); for(String l:ev.split("\r\n")){ int i=l.indexOf(':'); if(i<0)continue; String[] h=l.substring(0,i).split(";",2); m.computeIfAbsent(h[0],k->new ArrayList<>()).add(new String[]{h.length>1?h[1]:"",l.substring(i+1)}); } return m; }
  static TimeZone tz(String par,String v){ if(v.endsWith("Z")) return TimeZone.getTimeZone("UTC"); int i=par.indexOf("TZID="); return i<0?null:TimeZone.getTimeZone(par.substring(i+5)); }
  static void librecur(String txt,Instant s,Instant e) throws Throwable {
    var m=props(txt); show("rule:",()->{ if(!m.containsKey("RRULE")) return "no RRULE (RRULE expander only)";
      String[] d=m.get("DTSTART").get(0); TimeZone tz=tz(d[0],d[1]); var st=tz==null?org.dmfs.rfc5545.DateTime.parse(d[1]):org.dmfs.rfc5545.DateTime.parse(tz,d[1]);
      var r=new org.dmfs.rfc5545.recur.RecurrenceRule(m.get("RRULE").get(0)[1], org.dmfs.rfc5545.recur.RecurrenceRule.RfcMode.RFC5545_LAX);
      org.dmfs.rfc5545.RecurrenceSet rs=new org.dmfs.rfc5545.recurrenceset.OfRule(r,st);
      if(m.containsKey("EXDATE")){ for(String[] x:m.get("EXDATE")){ TimeZone t2=tz(x[0],x[1]); rs=new org.dmfs.rfc5545.recurrenceset.Difference(rs,new org.dmfs.rfc5545.recurrenceset.OfList(t2==null?TimeZone.getTimeZone("UTC"):t2,x[1])); } }
      var it=rs.iterator(); it.fastForward(new org.dmfs.rfc5545.DateTime(s.toEpochMilli())); List<String> o=new ArrayList<>(); while(it.hasNext()&&o.size()<12){ var x=it.next(); if(x.getTimestamp()>=e.toEpochMilli()) break; o.add(x.isAllDay()? x.toString()+"(date)" : z(new Date(x.getTimestamp()))); } return String.join(" ",o); });
  }
  static void google(String txt,Instant s,Instant e) throws Throwable {
    var m=props(txt); show("rule:",()->{ StringBuilder b=new StringBuilder(); for(String k:new String[]{"RRULE","RDATE","EXDATE"}) for(String[] x:m.getOrDefault(k,List.of())) b.append(k).append(x[0].isEmpty()?"":";"+x[0]).append(':').append(x[1]).append('\n'); if(b.length()==0) return "no recurrence properties (expander only)";
      String[] d=m.get("DTSTART").get(0); TimeZone tz=tz(d[0],d[1]); if(tz==null) tz=TimeZone.getTimeZone("UTC"); String v=d[1];
      var local=com.google.ical.values.IcalParseUtil.parseDateValue(v, tz); // DateValue in UTC when tz given
      var it=com.google.ical.iter.RecurrenceIteratorFactory.createRecurrenceIterator(b.toString(), com.google.ical.values.IcalParseUtil.parseDateValue(v.replace("Z","")), tz, true);
      com.google.ical.values.DateValue adv=com.google.ical.values.IcalParseUtil.parseDateValue(s.toString().replaceAll("[-:Z]","")); it.advanceTo(adv);
      List<String> o=new ArrayList<>(); String end=e.toString().replaceAll("[-:Z]",""); while(it.hasNext()&&o.size()<12){ String x=it.next().toString(); if(x.compareTo(end)>=0) break; o.add(x); } return String.join(" ",o); });
  }
}
