#!/usr/bin/env python3
"""Generate one .ics per case + index.tsv (case, window start, window end) into argv[1]."""
import sys, os
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
idx = []
NY = ";TZID=America/New_York"
VTZ = """BEGIN:VTIMEZONE
TZID:America/New_York
BEGIN:DAYLIGHT
DTSTART:20070311T020000
RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU
TZOFFSETFROM:-0500
TZOFFSETTO:-0400
TZNAME:EDT
END:DAYLIGHT
BEGIN:STANDARD
DTSTART:20071104T020000
RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU
TZOFFSETFROM:-0400
TZOFFSETTO:-0500
TZNAME:EST
END:STANDARD
END:VTIMEZONE"""
def fixed(tzid, off):
    return f"""BEGIN:VTIMEZONE
TZID:{tzid}
BEGIN:STANDARD
DTSTART:19700101T000000
TZOFFSETFROM:{off}
TZOFFSETTO:{off}
TZNAME:FIX
END:STANDARD
END:VTIMEZONE"""
def ev(*lines): 
    L = ["BEGIN:VEVENT", "UID:u1@example.com", "DTSTAMP:20240101T000000Z"]
    if not any(l.startswith("SUMMARY") for l in lines): L.append("SUMMARY:master")
    return "\n".join(L + list(lines) + ["END:VEVENT"])
def case(name, *evs, tz=VTZ, w=("20240101T000000Z", "20250101T000000Z")):
    body = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//probe//EN"]
    if tz: body.append(tz)
    body += list(evs) + ["END:VCALENDAR", ""]
    open(f"{out}/{name}.ics", "w", newline="").write("\n".join(body).replace("\n", "\r\n"))
    idx.append((name,) + w)
S = "DTSTART" + NY
case("c01a_dtend_spring", ev(S+":20240308T120000", "DTEND"+NY+":20240309T120000", "RRULE:FREQ=DAILY;COUNT=3"))
case("c01b_p1d_spring", ev(S+":20240308T120000", "DURATION:P1D", "RRULE:FREQ=DAILY;COUNT=3"))
case("c01c_dtend_autumn", ev(S+":20241101T120000", "DTEND"+NY+":20241102T120000", "RRULE:FREQ=DAILY;COUNT=3"))
case("c01d_p1d_autumn", ev(S+":20241101T120000", "DURATION:P1D", "RRULE:FREQ=DAILY;COUNT=3"))
case("c01e_pt24h_spring", ev(S+":20240308T120000", "DURATION:PT24H", "RRULE:FREQ=DAILY;COUNT=3"))
case("c02_overnight", ev(S+":20240308T220000", "DTEND"+NY+":20240309T080000", "RRULE:FREQ=DAILY;COUNT=3"))
case("c03a_gap_start", ev(S+":20240310T023000", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=2"))
case("c03b_overlap_start", ev(S+":20241103T013000", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=2"))
case("c03c_cross_gap", ev(S+":20240309T023000", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=3"))
case("c03d_cross_overlap", ev(S+":20241102T013000", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=3"))
case("c03e_hourly_gap", ev(S+":20240310T003000", "DURATION:PT5M", "RRULE:FREQ=HOURLY;COUNT=4"))
case("c03f_hourly_overlap", ev(S+":20241103T003000", "DURATION:PT5M", "RRULE:FREQ=HOURLY;COUNT=4"))
case("c04_allday", ev("DTSTART;VALUE=DATE:20240304", "DTEND;VALUE=DATE:20240306", "RRULE:FREQ=WEEKLY;COUNT=3"))
case("c04b_allday_noend", ev("DTSTART;VALUE=DATE:20240304", "RRULE:FREQ=WEEKLY;COUNT=2"))
M = [S+":20240506T120000", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=5"]
def ov(rid, start, *x, rng="", summ="override"):
    return ev(f"RECURRENCE-ID{rng}{NY}:{rid}", f"{S}:{start}", "SUMMARY:"+summ, *(x or ("DURATION:PT1H",)))
O3 = ov("20240508T120000", "20240508T180000")
case("c05a_override", ev(*M), O3)
case("c05b_override_exdate", ev(*M, "EXDATE"+NY+":20240508T120000"), O3)
case("c05c_cancelled", ev(*M), ov("20240508T120000", "20240508T120000", "DURATION:PT1H", "STATUS:CANCELLED", summ="cancelled"))
case("c05d_override_first", O3, ev(*M))
case("c05e_override_utc_rid", ev(*M), ev("RECURRENCE-ID:20240508T160000Z", S+":20240508T180000", "DURATION:PT1H", "SUMMARY:override"))
M6 = [S+":20240506T120000", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=6"]
T = ov("20240508T120000", "20240508T130000", rng=";RANGE=THISANDFUTURE", summ="taf")
case("c06a_taf", ev(*M6), T)
case("c06b_taf_then_single", ev(*M6), T, ov("20240510T120000", "20240510T200000", summ="single"))
case("c06c_taf_duration", ev(*M6), ov("20240508T120000", "20240508T130000", "DURATION:PT3H", rng=";RANGE=THISANDFUTURE", summ="taf"))
case("c07_unmatched", ev(*M), ov("20240508T090000", "20240508T180000"))
case("c08a_rdate_period", ev(*M[:2], "RRULE:FREQ=DAILY;COUNT=2", "RDATE;VALUE=PERIOD:20240601T160000Z/PT3H,20240602T160000Z/20240602T180000Z"))
case("c08a2_rdate_period_only", ev(*M[:2], "RDATE;VALUE=PERIOD:20240601T160000Z/PT3H"))
case("c08b_exdate_date", ev(*M, "EXDATE;VALUE=DATE:20240508"))
case("c08c_rrule_rdate", ev(*M[:2], "RRULE:FREQ=DAILY;COUNT=2", "RDATE"+NY+":20240601T120000"))
case("c08d_rdate_dup", ev(*M[:2], "RRULE:FREQ=DAILY;COUNT=2", "RDATE"+NY+":20240507T120000"))
case("c08e_rdate_multi_exdate_multi", ev(*M, "RDATE"+NY+":20240601T120000,20240602T120000", "EXDATE"+NY+":20240507T120000,20240508T120000"))
J = [":20240701T120000", "DURATION:PT1H"]
case("c09a_custom_vtz", ev(S+J[0], J[1]), tz=fixed("America/New_York", "-0500"))
case("c09a2_custom_vtz_rrule", ev(S+J[0], J[1], "RRULE:FREQ=DAILY;COUNT=2"), tz=fixed("America/New_York", "-0500"))
case("c09b_unknown_tzid", ev("DTSTART;TZID=Nowhere/Unknown"+J[0], J[1]), tz=None)
case("c09b2_iana_no_vtz", ev(S+J[0], J[1]), tz=None)
case("c09b3_private_tzid_vtz", ev("DTSTART;TZID=My Zone"+J[0], J[1]), tz=fixed("My Zone", "+0330"))
case("c09c_windows", ev("DTSTART;TZID=Eastern Standard Time"+J[0], J[1]), tz=None)
case("c09c2_windows_vtz", ev("DTSTART;TZID=Eastern Standard Time"+J[0], J[1]), tz=VTZ.replace("TZID:America/New_York", "TZID:Eastern Standard Time"))
case("c09d_floating", ev("DTSTART"+J[0], J[1]), tz=None)
D9 = [S+":20240506T090000", "DURATION:PT1H"]
case("c10a_count_exdate", ev(*D9, "RRULE:FREQ=DAILY;COUNT=5", "EXDATE"+NY+":20240507T090000"))
case("c10b_until_utc_at", ev(*D9, "RRULE:FREQ=DAILY;UNTIL=20240508T130000Z"))
case("c10b2_until_utc_before", ev(*D9, "RRULE:FREQ=DAILY;UNTIL=20240508T125959Z"))
case("c10c_until_date", ev(*D9, "RRULE:FREQ=DAILY;UNTIL=20240508"))
case("c10d_setpos", ev(S+":20240131T090000", "DURATION:PT1H", "RRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=4"))
case("c10e_weekno", ev(S+":20240513T090000", "DURATION:PT1H", "RRULE:FREQ=YEARLY;BYWEEKNO=20;COUNT=3"), w=("20240101T000000Z", "20300101T000000Z"))
case("c10f_monthly31", ev(S+":20240131T090000", "DURATION:PT1H", "RRULE:FREQ=MONTHLY;COUNT=4"))
case("c10g_bmd_minus31", ev(S+":20240101T090000", "DURATION:PT1H", "RRULE:FREQ=MONTHLY;BYMONTHDAY=-31;COUNT=4"))
case("c10h_dtstart_nomatch", ev(S+":20240507T090000", "DURATION:PT1H", "RRULE:FREQ=WEEKLY;BYDAY=MO;COUNT=3"))
W = ("20120101T000000Z", "20190101T000000Z")
def dd(d, r): return ev("DTSTART;VALUE=DATE:"+d, "RRULE:"+r)
for s in ("OMIT", "BACKWARD", "FORWARD"):
    case(f"c11a_monthly31_{s}", dd("20140131", f"RSCALE=GREGORIAN;FREQ=MONTHLY;SKIP={s};COUNT=4"), tz=None, w=W)
    case(f"c11b_feb29_{s}", dd("20120229", f"RSCALE=GREGORIAN;FREQ=YEARLY;SKIP={s};COUNT=5"), tz=None, w=("20120101T000000Z", "20300101T000000Z"))
case("c11c_chinese", dd("20130210", "RSCALE=CHINESE;FREQ=YEARLY;COUNT=5"), tz=None, w=W)
case("c11d_ethiopic", dd("20130906", "RSCALE=ETHIOPIC;FREQ=MONTHLY;BYMONTH=13;COUNT=5"), tz=None, w=W)
case("c11e_hebrew", dd("20140208", "RSCALE=HEBREW;FREQ=YEARLY;BYMONTH=5L;BYMONTHDAY=8;SKIP=FORWARD;COUNT=5"), tz=None, w=W)
Q = ("20240510T120000Z", "20240510T140000Z")
def z(a, b): return ev("DTSTART:"+a, *( ["DTEND:"+b] if b else []))
case("c12a_running", z("20240510T110000Z", "20240510T130000Z"), tz=None, w=Q)
case("c12b_ends_at_start", z("20240510T110000Z", "20240510T120000Z"), tz=None, w=Q)
case("c12c_starts_at_end", z("20240510T140000Z", "20240510T150000Z"), tz=None, w=Q)
case("c12d_zero_at_start", z("20240510T120000Z", None), tz=None, w=Q)
case("c12e_zero_at_end", z("20240510T140000Z", None), tz=None, w=Q)
case("c12f_running_rrule", ev("DTSTART:20240508T110000Z", "DTEND:20240508T130000Z", "RRULE:FREQ=DAILY"), tz=None, w=Q)
case("c12g_override_into_window", ev("DTSTART:20240501T110000Z", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=3"),
     ev("RECURRENCE-ID:20240502T110000Z", "DTSTART:20240510T123000Z", "DURATION:PT1H", "SUMMARY:override"), tz=None, w=Q)
case("c12h_override_out_of_window", ev("DTSTART:20240508T123000Z", "DURATION:PT1H", "RRULE:FREQ=DAILY;COUNT=5"),
     ev("RECURRENCE-ID:20240510T123000Z", "DTSTART:20240520T123000Z", "DURATION:PT1H", "SUMMARY:override"), tz=None, w=Q)
case("c12i_zero_rrule_at_start", ev("DTSTART:20240508T120000Z", "RRULE:FREQ=DAILY"), tz=None, w=Q)
# robustness
def raw(name, text, w=("20240101T000000Z", "20250101T000000Z")):
    open(f"{out}/{name}.ics", "w", newline="").write(text.replace("\n", "\r\n")); idx.append((name,)+w)
H = "BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//probe//EN\n"
raw("c13a_unterminated", H + "BEGIN:VEVENT\nUID:u1@example.com\nDTSTAMP:20240101T000000Z\nDTSTART:20240701T120000Z\nDURATION:PT1H\n")
raw("c13b_10mb_line", H + ev("DTSTART:20240701T120000Z", "DURATION:PT1H", "DESCRIPTION:" + "x"*10_000_000) + "\nEND:VCALENDAR\n")
N = 100_000
raw("c13c_nested", H + "BEGIN:X-A\n"*N + "END:X-A\n"*N + ev("DTSTART:20240701T120000Z", "DURATION:PT1H") + "\nEND:VCALENDAR\n")
case("c13d_secondly_far", ev("DTSTART:20000101T000000Z", "DURATION:PT0S", "RRULE:FREQ=SECONDLY;COUNT=1000000000"), tz=None, w=("20300101T000000Z", "20300101T000003Z"))
case("c13e_year9999", ev("DTSTART:99991230T120000Z", "DURATION:PT1H", "RRULE:FREQ=DAILY"), tz=None, w=("99991229T000000Z", "99991231T235959Z"))
case("c13f_negative_dur", ev("DTSTART:20240701T120000Z", "DURATION:-PT1H"), tz=None)
case("c13g_dtend_before", z("20240701T120000Z", "20240701T110000Z"), tz=None)
case("c13h_never", ev("DTSTART:20240101T120000Z", "DURATION:PT1H", "RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30"), tz=None)
case("c13i_bad_rrule", ev("DTSTART:20240701T120000Z", "DURATION:PT1H", "RRULE:FREQ=DAILY;INTERVAL=0;COUNT=2"), tz=None)

# second round, added after seeing first results
NOV = [S+":20240506T120000", "DURATION:PT1H"]
case("c14a_overnight_no_vtz", ev(S+":20240308T220000", "DTEND"+NY+":20240309T080000", "RRULE:FREQ=DAILY;COUNT=3"), tz=None)
case("c14b_rdate_period_end_only", ev(*M[:2], "RDATE;VALUE=PERIOD:20240602T160000Z/20240602T180000Z"))
case("c14c_rdate_utc", ev(*M[:2], "RRULE:FREQ=DAILY;COUNT=2", "RDATE:20240601T160000Z"))
for s in ("OMIT", "BACKWARD", "FORWARD"):
    case(f"c14d_bymonthday31_{s}", dd("20140131", f"RSCALE=GREGORIAN;FREQ=MONTHLY;BYMONTHDAY=31;SKIP={s};COUNT=4"), tz=None, w=W)
case("c14e_islamic_civil", dd("20130805", "RSCALE=ISLAMIC-CIVIL;FREQ=YEARLY;COUNT=4"), tz=None, w=W)
case("c14f_hourly_overlap_c8", ev(S+":20241103T003000", "DURATION:PT5M", "RRULE:FREQ=HOURLY;COUNT=8"))
case("c14g_taf_dtend", ev(*M6), ev(f"RECURRENCE-ID;RANGE=THISANDFUTURE{NY}:20240508T120000", S+":20240508T130000", "DTEND"+NY+":20240508T160000", "SUMMARY:taf"))
case("c14h_override_duration", ev(*M), ov("20240508T120000", "20240508T180000", "DURATION:PT3H"))
case("c14i_override_dtend", ev(*M), ov("20240508T120000", "20240508T180000", "DTEND"+NY+":20240508T210000"))
case("c14j_exdate_moved_time", ev(*M, "EXDATE"+NY+":20240508T180000"), O3)
case("c14k_two_uids", ev(*M), O3.replace("u1@", "u2@"))
case("c14l_override_first_instance", ev(*M), ov("20240506T120000", "20240506T180000"))
case("c14m_secondly_small", ev("DTSTART:20240510T000000Z", "DURATION:PT0S", "RRULE:FREQ=SECONDLY;COUNT=100000"), tz=None, w=("20240510T030000Z", "20240510T030003Z"))
case("c14n_dtend_other_zone", ev(S+":20240308T220000", "DTEND;TZID=Europe/London:20240309T050000", "RRULE:FREQ=DAILY;COUNT=3"), tz=None)
case("c14o_cancelled_free_busy_single", ev("DTSTART:20240510T123000Z", "DURATION:PT1H", "STATUS:CANCELLED"), tz=None, w=Q)
case("c14p_transparent", ev("DTSTART:20240510T123000Z", "DURATION:PT1H", "TRANSP:TRANSPARENT"), tz=None, w=Q)
# third round: RRULE claims taken from the shipmonk/rrule README, checked here
U = ("20240101T000000Z", "20400101T000000Z")
case("c15a_daily_setpos", ev("DTSTART:20240506T090000Z", "DURATION:PT1H", "RRULE:FREQ=DAILY;BYHOUR=9,17;BYSETPOS=-1;COUNT=3"), tz=None, w=U)
case("c15b_weekno_minus53", ev("DTSTART:20240101T090000Z", "DURATION:PT1H", "RRULE:FREQ=YEARLY;BYWEEKNO=-53;BYDAY=MO;COUNT=2"), tz=None, w=U)
case("c15c_skip_byday", dd("20140131", "RSCALE=GREGORIAN;FREQ=MONTHLY;BYMONTHDAY=31;BYDAY=MO,TU,WE,TH,FR,SA,SU;SKIP=FORWARD;COUNT=4"), tz=None, w=W)
case("c15d_hourly_byminute", ev("DTSTART:20240506T093000Z", "DURATION:PT1M", "RRULE:FREQ=HOURLY;BYMINUTE=0,30,45;COUNT=4"), tz=None, w=U)
case("c15e_yearly_bymonthday", ev("DTSTART:20240310T090000Z", "DURATION:PT1H", "RRULE:FREQ=YEARLY;BYMONTHDAY=10;COUNT=3"), tz=None, w=U)
with open(f"{out}/index.tsv", "w") as f:
    for r in idx: f.write("\t".join(r) + "\n")
print(len(idx), "cases")
