/* usage: libical_probe file.ics start end ; prints UTC spans from icalcomponent_foreach_recurrence per VEVENT */
#include <libical/ical.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
static void p(time_t t){ char b[40]; struct tm g; gmtime_r(&t,&g); strftime(b,sizeof b,"%Y%m%dT%H%M%SZ",&g); fputs(b,stdout);}
static int n=0;
#if ICAL_MAJOR_VERSION >= 4
static void cb(icalcomponent*c,const struct icaltime_span*s,void*d)
#else
static void cb(icalcomponent*c,struct icaltime_span*s,void*d)
#endif
{ if(n++<12){ p(s->start); putchar('/'); p(s->end); printf("[%s%s] ", (const char*)d, s->is_busy?"":",free"); } }
int main(int a,char**v){ FILE*f=fopen(v[1],"rb"); fseek(f,0,SEEK_END); long l=ftell(f); rewind(f); char*b=malloc(l+1); fread(b,1,l,f); b[l]=0;
 icalcomponent*r=icalparser_parse_string(b); if(!r){ printf("PARSE-FAIL icalerrno=%s\n", icalerror_strerror(icalerrno)); return 0;}
 struct icaltimetype s=icaltime_from_string(v[2]), e=icaltime_from_string(v[3]);
 int ev=0;
 for(icalcomponent*c=icalcomponent_get_first_component(r,ICAL_VEVENT_COMPONENT);c;c=icalcomponent_get_next_component(r,ICAL_VEVENT_COMPONENT)){ ev++;
  icalproperty*q=icalcomponent_get_first_property(c,ICAL_SUMMARY_PROPERTY);
  icalerrno=0; icalcomponent_foreach_recurrence(c,s,e,cb,(void*)(q?icalproperty_get_summary(q):"?")); if(icalerrno) printf("{icalerrno=%s} ", icalerror_strerror(icalerrno)); }
 printf("(%d instances, %d VEVENT, %d parse errors)\n", n, ev, icalcomponent_count_errors(r)); return 0; }
