# make cases_vtz: same cases with a correct America/New_York VTIMEZONE embedded
import json,sys
B=sys.argv[1]; c=json.load(open(f"{B}/cases/cases.json")); o={}
V="\r\n".join(["BEGIN:VTIMEZONE","TZID:America/New_York","BEGIN:DAYLIGHT","TZOFFSETFROM:-0500","TZOFFSETTO:-0400","TZNAME:EDT","DTSTART:20070311T020000","RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU","END:DAYLIGHT","BEGIN:STANDARD","TZOFFSETFROM:-0400","TZOFFSETTO:-0500","TZNAME:EST","DTSTART:20071104T020000","RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU","END:STANDARD","END:VTIMEZONE",""])
for n,k in c.items():
    s=open(f"{B}/cases/{n}.ics",newline="").read()
    if "TZID=America/New_York" not in s or "VTIMEZONE" in s: continue
    open(f"{B}/cases/v_{n}.ics","w",newline="").write(s.replace("BEGIN:VEVENT",V+"BEGIN:VEVENT",1)); o["v_"+n]=k
json.dump(o,open(f"{B}/cases/cases_v.json","w"))
