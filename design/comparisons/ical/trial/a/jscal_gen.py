# JSCalendar cases with hand-derived expected spans. usage: python3 -I jscal_gen.py B
import json,sys
B=sys.argv[1]; C={}
def c(n,exp,rule=None,ov=None,fr="2024-01-01T00:00:00",to="2025-01-01T00:00:00",**k):
    o={"@type":"Event","uid":"u1","updated":"2024-01-01T00:00:00Z","title":"X","timeZone":"America/New_York"}; o.update(k)
    if rule: o["rule"]={"@type":"RecurrenceRule",**rule}
    if ov: o["recurrenceOverrides"]=ov
    C[n]={"obj":o,"exp":exp,"from":fr,"to":to}
D={"frequency":"daily","count":3}
c("j1_p1d_dst",["2024-03-08T17:00Z/2024-03-09T17:00Z","2024-03-09T17:00Z/2024-03-10T16:00Z","2024-03-10T16:00Z/2024-03-11T16:00Z"],D,start="2024-03-08T12:00:00",duration="P1D")
c("j2_pt24h_dst",["2024-03-08T17:00Z/2024-03-09T17:00Z","2024-03-09T17:00Z/2024-03-10T17:00Z","2024-03-10T16:00Z/2024-03-11T16:00Z"],D,start="2024-03-08T12:00:00",duration="PT24H")
c("j3_override_move_dur",["2024-06-03T16:00Z/2024-06-03T17:00Z","2024-06-04T19:00Z/2024-06-04T20:30Z","2024-06-05T16:00Z/2024-06-05T17:00Z"],D,{"2024-06-04T12:00:00":{"start":"2024-06-04T15:00:00","duration":"PT90M"}},start="2024-06-03T12:00:00",duration="PT1H")
c("j4_override_excluded",["2024-06-03T16:00Z/2024-06-03T17:00Z","2024-06-05T16:00Z/2024-06-05T17:00Z"],D,{"2024-06-04T12:00:00":{"excluded":True}},start="2024-06-03T12:00:00",duration="PT1H")
c("j5_override_extra_empty",["2024-06-03T16:00Z/2024-06-03T17:00Z","2024-06-04T16:00Z/2024-06-04T17:00Z","2024-06-05T16:00Z/2024-06-05T17:00Z","2024-06-10T13:00Z/2024-06-10T14:00Z"],D,{"2024-06-10T09:00:00":{}},start="2024-06-03T12:00:00",duration="PT1H")
c("j6_override_moves_into_window",["2024-06-20T16:00Z/2024-06-20T17:00Z"],D,{"2024-06-04T12:00:00":{"start":"2024-06-20T12:00:00"}},"2024-06-20T00:00:00","2024-06-21T00:00:00",start="2024-06-03T12:00:00",duration="PT1H")
c("j7_gap",["2024-03-09T07:30Z/2024-03-09T08:30Z","2024-03-10T07:30Z/2024-03-10T08:30Z","2024-03-11T06:30Z/2024-03-11T07:30Z"],D,start="2024-03-09T02:30:00",duration="PT1H")
c("j8_overlap",["2024-11-02T05:30Z/2024-11-02T06:30Z","2024-11-03T05:30Z/2024-11-03T06:30Z","2024-11-04T06:30Z/2024-11-04T07:30Z"],D,start="2024-11-02T01:30:00",duration="PT1H")
c("j9_skip_forward",["2024-01-31T17:00Z/2024-01-31T18:00Z","2024-03-01T17:00Z/2024-03-01T18:00Z","2024-03-31T16:00Z/2024-03-31T17:00Z"],{"frequency":"monthly","count":3,"skip":"forward"},start="2024-01-31T12:00:00",duration="PT1H")
c("j10_skip_backward",["2024-01-31T17:00Z/2024-01-31T18:00Z","2024-02-29T17:00Z/2024-02-29T18:00Z","2024-03-31T16:00Z/2024-03-31T17:00Z"],{"frequency":"monthly","count":3,"skip":"backward"},start="2024-01-31T12:00:00",duration="PT1H")
c("j11_rscale_hebrew",["2024-10-03T16:00Z/2024-10-03T17:00Z","2025-09-23T16:00Z/2025-09-23T17:00Z"],{"frequency":"yearly","count":2,"rscale":"hebrew"},None,"2024-01-01T00:00:00","2026-01-01T00:00:00",start="2024-10-03T12:00:00",duration="PT1H")
c("j12_until_local_inclusive",["2024-03-09T17:00Z/2024-03-09T18:00Z","2024-03-10T16:00Z/2024-03-10T17:00Z"],{"frequency":"daily","until":"2024-03-10T12:00:00"},start="2024-03-09T12:00:00",duration="PT1H")
c("j13_override_changes_zone",["2024-06-03T16:00Z/2024-06-03T17:00Z","2024-06-04T10:00Z/2024-06-04T11:00Z","2024-06-05T16:00Z/2024-06-05T17:00Z"],D,{"2024-06-04T12:00:00":{"timeZone":"Europe/Berlin"}},start="2024-06-03T12:00:00",duration="PT1H")
c("j14_excluded_with_count",["2024-06-03T16:00Z/2024-06-03T17:00Z","2024-06-04T16:00Z/2024-06-04T17:00Z"],D,{"2024-06-05T12:00:00":{"excluded":True}},start="2024-06-03T12:00:00",duration="PT1H")
c("j15_mixed_dur_p1dt1h",["2024-03-09T17:00Z/2024-03-10T17:00Z"],None,start="2024-03-09T12:00:00",duration="P1DT1H")
json.dump(C,open(f"{B}/cases/jscal/cases.json","w"),indent=1)
