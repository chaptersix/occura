import sys,datetime as dt
eng,path,frm,to=sys.argv[1:5]
UTC=dt.timezone.utc
P=lambda s:dt.datetime.strptime(s,"%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=UTC)
F,T=P(frm),P(to)
raw=open(path,newline="").read()
def f(x):
    if x is None: return "?"
    if isinstance(x,dt.datetime):
        if x.tzinfo is None: s=x.strftime("%Y-%m-%dT%H:%M:%S")+"(floating)"
        else: s=x.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%S")+"Z"
        return s.replace(":00Z","Z").replace(":00(","(")
    return x.isoformat()
out=[]
def add(s,e,tag=""): out.append(f"{f(s)}/{f(e)}{'#'+tag if tag else ''}")
if eng=="dateutil":
    from dateutil.rrule import rrulestr
    from dateutil import tz
    un=raw.replace("\r\n","\n").replace("\n ","")
    v=un.split("BEGIN:VEVENT\n")[1].split("END:VEVENT")[0].split("\n")
    keep=[l for l in v if l.split(":")[0].split(";")[0] in("DTSTART","RRULE","RDATE","EXDATE","EXRULE")]
    r=rrulestr("\n".join(keep),forceset=True,tzids=tz.gettz)
    n=0
    import itertools
    if not any(l.startswith("RRULE") for l in keep): print("(note: rruleset without RRULE yields RDATE only)")
    for d in r:
        c=d if d.tzinfo else d.replace(tzinfo=UTC)
        if c>=T: break
        if c>=F: add(d,None)
        if len(out)>50: break
elif eng=="rie":
    import icalendar,recurring_ical_events as rie
    cal=icalendar.Calendar.from_ical(raw)
    for e in rie.of(cal).between(F,T):
        add(e["DTSTART"].dt,e["DTEND"].dt if "DTEND" in e else None,str(e.get("SUMMARY",""))+(":"+str(e["STATUS"]) if "STATUS" in e else ""))
elif eng=="ical":
    from ical.calendar_stream import IcsCalendarStream
    cal=IcsCalendarStream.calendar_from_ics(raw)
    for e in cal.timeline_tz(UTC).overlapping(F,T):
        add(e.start,e.end,str(e.summary)+(":"+e.status.value if e.status else ""))
        if len(out)>50: break
elif eng=="icalevents":
    from icalevents import icalevents
    for e in icalevents.events(string_content=raw,start=F,end=T,sort=True):
        add(e.start,e.end,str(e.summary)+(":"+str(e.status) if e.status else "")+(":allday" if e.all_day else ""))
elif eng=="ics":
    from ics import Calendar
    c=Calendar(raw)
    for e in c.events: add(e.begin.datetime if e.begin else None,e.end.datetime if e.end else None,str(e.name)+(":allday" if e.all_day else ""))
elif eng=="khal":
    import pytz
    from khal.khalendar.backend import SQLiteDb
    from khal.icalendar import split_ics
    loc=dict(local_timezone=pytz.UTC,default_timezone=pytz.UTC,timeformat="%H:%M",dateformat="%d.%m.",longdateformat="%d.%m.%Y",datetimeformat="%d.%m. %H:%M",longdatetimeformat="%d.%m.%Y %H:%M",unicode_symbols=True,firstweekday=0,weeknumbers=False)
    db=SQLiteDb(["c"],":memory:",locale=loc)
    for i,s in enumerate(split_ics(raw,False,pytz.UTC)): db.update(s,href=str(i),calendar="c")
    import icalendar
    def summ(item,ref):
        cal=icalendar.Calendar.from_ical(item)
        for ev in cal.walk("VEVENT"):
            pass
        return ref if ref=="PROTO" else "ref"
    for item,href,s,e,ref,etag,cal in db.get_localized(F,T): add(s,e,summ(item,ref))
    for item,href,s,e,ref,etag,cal in db.get_floating(F.replace(tzinfo=None),T.replace(tzinfo=None)):
        add(s,e,summ(item,ref))
if len(out)>8 and eng not in(): print(f"({len(out)}{'+' if len(out)>50 else ''} results) "+" ".join(sorted(out)[:4])+" ...")
else: print(" ".join(sorted(out)) or "(none)")
