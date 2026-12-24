use chrono::{DateTime,Utc,TimeZone};
use std::fmt::Display;
type R=Result<(),String>;
fn es<T:std::fmt::Debug>(e:T)->String{let s=format!("{e:?}");s.chars().take(260).collect()}
fn iso(secs:i64)->String{let d=Utc.timestamp_opt(secs,0).single();match d{Some(d)=>d.format("%Y-%m-%dT%H:%M:%SZ").to_string().replace(":00Z","Z"),None=>format!("epoch{secs}")}}
struct O{v:Vec<String>}
impl O{fn add(&mut self,s:impl Display,e:impl Display,t:&str){self.v.push(format!("{s}/{e}{}{t}",if t.is_empty(){""}else{"#"}));}}
fn lines(raw:&str)->Vec<String>{let u=raw.replace("\r\n","\n").replace("\n ","").replace("\n\t","");
 let v=u.split("BEGIN:VEVENT\n").nth(1).unwrap_or("").split("END:VEVENT").next().unwrap_or("").to_string();
 v.lines().filter(|l|{let n=l.split([':',';']).next().unwrap_or("");["DTSTART","RRULE","RDATE","EXDATE","EXRULE"].contains(&n)}).map(|s|s.to_string()).collect()}
fn main(){let a:Vec<String>=std::env::args().collect();let raw=std::fs::read_to_string(&a[2]).unwrap();
 let p=|s:&str|DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
 let (f,t)=(p(&a[3]),p(&a[4]));let (fs,ts)=(f.timestamp(),t.timestamp());let mut o=O{v:vec![]};
 let r=run(&a[1],&raw,f,t,fs,ts,&mut o);
 o.v.sort();
 if let Err(e)=r{println!("ERROR {e}");if o.v.is_empty(){std::process::exit(3)}}
 if o.v.is_empty(){println!("(none)")}else if o.v.len()>8{println!("({} results) {} ...",o.v.len(),o.v[..4].join(" "))}else{println!("{}",o.v.join(" "))}}
fn run(eng:&str,raw:&str,f:DateTime<Utc>,t:DateTime<Utc>,fs:i64,ts:i64,o:&mut O)->R{
 let summ=|i:usize|->String{ // i-th component's SUMMARY by document order of VEVENT
  let u=raw.split("BEGIN:VEVENT").nth(i+1).unwrap_or("");let g=|k:&str|u.lines().find(|l|l.starts_with(k)).map(|l|l[k.len()..].trim().to_string());
  let mut s=g("SUMMARY:").unwrap_or_default();if let Some(x)=g("STATUS:"){s+=":";s+=&x;}s};
 match eng{
 "rrule"=>{let s:rrule::RRuleSet=lines(raw).join("\n").parse().map_err(es)?;
   let r=s.after(f.with_timezone(&rrule::Tz::UTC)).before(t.with_timezone(&rrule::Tz::UTC)).all(1000);
   if r.limited{println!("(limited)")} for d in r.dates{o.add(iso(d.timestamp()),"?","");}}
 "rrule2"=>{let s:rrule2::RRuleSet=lines(raw).join("\n").parse().map_err(es)?;
   let r=s.after(f.with_timezone(&rrule2::Tz::UTC)).before(t.with_timezone(&rrule2::Tz::UTC)).all(1000);
   if r.limited{println!("(limited)")} for d in r.dates{o.add(iso(d.timestamp()),"?","");}}
 "icalendar"=>{use icalendar::{Calendar,CalendarComponent,EventLike,Component};let c:Calendar=raw.parse().map_err(|e:String|e.chars().take(200).collect::<String>())?;
   for x in &c.components{if let CalendarComponent::Event(e)=x{let tag=e.get_summary().unwrap_or("").to_string();
     if e.property_value("RECURRENCE-ID").is_some(){println!("(override left as separate component: {tag})");continue;}
     let s=e.get_recurrence().map_err(es)?;let r=s.after(f.with_timezone(&rrule::Tz::UTC)).before(t.with_timezone(&rrule::Tz::UTC)).all(1000);
     for d in r.dates{o.add(iso(d.timestamp()),"?",&tag);}}}}
 "calcard"=>{use calcard::icalendar::{ICalendar,ICalendarProperty,dates::TimeOrDelta};use calcard::common::timezone::Tz;
   let c=ICalendar::parse(raw).map_err(es)?;let r=c.expand_dates(Tz::UTC,3000);
   for e in &r.errors{println!("(error {})",es(e));}
   for e in r.events{let s=e.start.timestamp();let n=match e.end{TimeOrDelta::Time(x)=>x.timestamp(),TimeOrDelta::Delta(d)=>s+d.num_seconds()};
     if s>=ts||(n<=fs&&!(n==s&&s>=fs)){continue;}
     let k=&c.components[e.comp_id as usize];let g=|p:&ICalendarProperty|k.property(p).and_then(|x|x.values.first()).and_then(|v|v.as_text()).unwrap_or("").to_string();
     let mut tag=g(&ICalendarProperty::Summary);let i=raw.split("BEGIN:VEVENT").skip(1).position(|b|b.contains(&format!("SUMMARY:{tag}\r")));if let Some(i)=i{tag=summ(i)}
     o.add(iso(s),iso(n),&tag);}}
 "calcardnext"=>{use calcard_next::icalendar::{ICalendar,ICalendarProperty,dates::TimeOrDelta};use calcard_next::common::timezone::Tz;use jiff1::Timestamp;
   let c=ICalendar::parse(raw).map_err(es)?;let r=c.expand_dates_between(Tz::UTC,Timestamp::from_second(fs).unwrap(),Timestamp::from_second(ts).unwrap(),3000);
   for e in &r.errors{println!("(error {})",es(e));}
   for e in r.events{let s=e.start.timestamp().as_second();let n=match e.end{TimeOrDelta::Time(x)=>x.timestamp().as_second(),TimeOrDelta::Delta(d)=>s+d.as_secs()};
     let k=&c.components[e.comp_id as usize];let mut tag=k.property(&ICalendarProperty::Summary).and_then(|x|x.values.first()).and_then(|v|v.as_text()).unwrap_or("").to_string();
     let i=raw.split("BEGIN:VEVENT").skip(1).position(|b|b.contains(&format!("SUMMARY:{tag}\r")));if let Some(i)=i{tag=summ(i)}
     o.add(iso(s),iso(n),&tag);}}
 "icalrs"=>{use ical::{recur::instant::IcalRecurTimeline,tree::cst::IcalCst,tzdb};
   let c=IcalCst::parse(raw).map_err(es)?;let c=c.decode();let y=2040;let z=tzdb::zones(&c.components,y);
   let mut uids:Vec<&str>=raw.lines().filter_map(|l|l.strip_prefix("UID:")).collect();uids.dedup();
   for u in uids{let tl=IcalRecurTimeline::of_uid(&c.components,u,&z);
     for x in tl.expand(fs,ts).take(60){let d=|s:i64|{if x.date{iso(s)[..10].to_string()}else if x.floating&&!raw.contains("00Z"){format!("{}(floating)",iso(s).trim_end_matches('Z'))}else{iso(s)}};o.add(d(x.start),d(x.end),if x.over{"over"}else{""});}}}
 "ical_rust"=>{use ical_rust::{VCalendar,DateOrDateTime};let c:VCalendar=raw.parse().map_err(es)?;let w=|d|DateOrDateTime::DateTime{utc:d,tz:None};
   let g=|d:&DateOrDateTime|match d{DateOrDateTime::WholeDay(x)=>x.to_string(),DateOrDateTime::DateTime{utc,..}=>iso(utc.timestamp())};
   for (e,r) in c.occurrences_between(w(f),w(t)).map_err(es)?{o.add(g(&r.start),g(&r.end),&format!("{}{}",e.summary,e.status.as_ref().map(|s|format!(":{s}")).unwrap_or_default()));}}
 "kernoid"=>{let c=kernoid_pim::ical::parse(raw).map_err(es)?;use jiff1::Timestamp;
   let x=kernoid_pim::expand::expand(&c,&jiff1::tz::TimeZone::UTC,Some((Timestamp::from_second(fs).unwrap(),Timestamp::from_second(ts).unwrap())),1000);
   if !x.complete{println!("(incomplete)")}
   for i in x.instances{let k=&c.components[i.component];let mut tag=k.property("SUMMARY").map(|p|p.value.clone()).unwrap_or_default();if let Some(s)=k.property("STATUS"){tag+=":";tag+=&s.value;}
     let d=|s:i64|if i.all_day{iso(s)[..10].to_string()}else{iso(s)};o.add(d(i.start.as_second()),d(i.end.as_second()),&tag);}}
 "sabreport"=>{use laravel_rust_vobject_core::{Reader,ReadOptions,Charset,Limits,Writer};use jiff1::Timestamp;
   let c=Reader::read(raw,ReadOptions::NONE,Charset::Utf8,).map_err(es)?;let u=jiff1::tz::TimeZone::UTC;let z=|s|Timestamp::from_second(s).unwrap().to_zoned_datetime(u.clone());
   let x=c.expand(&z(fs),&z(ts),Some(&u),Limits::default()).map_err(es)?;let s=Writer::write(&x);
   for b in s.split("BEGIN:VEVENT").skip(1){let g=|k:&str|b.lines().find(|l|l.split([':',';']).next()==Some(k)).map(|l|l.rsplit(':').next().unwrap().trim().to_string());
     let p=|v:Option<String>|v.map(|v|if v.len()==8{format!("{}-{}-{}",&v[..4],&v[4..6],&v[6..8])}else{format!("{}-{}-{}T{}:{}{}{}",&v[..4],&v[4..6],&v[6..8],&v[9..11],&v[11..13],if &v[13..15]=="00"{String::new()}else{format!(":{}",&v[13..15])},&v[15..])}).unwrap_or("?".into());
     let e=if g("DTEND").is_some(){p(g("DTEND"))}else if let (Some(d),Some(s))=(g("DURATION"),g("DTSTART")){ // output start is UTC, so end = UTC start + DURATION
       let sp:jiff1::Span=d.parse().map_err(es)?;let z:jiff1::Timestamp=p(Some(s)).replace('Z',":00Z").replace(":00:00Z",":00Z").parse::<jiff1::Timestamp>().or_else(|_|format!("{}:00Z",p(g("DTSTART")).trim_end_matches('Z')).parse()).map_err(es)?;
       iso(z.to_zoned_datetime(jiff1::tz::TimeZone::UTC).checked_add(sp).map_err(es)?.timestamp().as_second())}else{"none".into()};
     o.add(p(g("DTSTART")),e,&format!("{}{}",g("SUMMARY").unwrap_or_default(),g("STATUS").map(|s|format!(":{s}")).unwrap_or_default()));}}
 "icalkit"=>{use icalkit::{Engine,recurrence::Window};let e=Engine::builder().build();let mut s=e.session();let c=s.parse(raw.as_bytes()).map_err(es)?;
   let w=Window::new(jiff02::Timestamp::from_second(fs).unwrap(),jiff02::Timestamp::from_second(ts).unwrap()).ok_or("window")?;
   let mut u:Vec<&str>=raw.lines().filter_map(|l|l.strip_prefix("UID:")).collect();u.dedup();
   for uid in u{let mut it=match c.occurrences(&mut s,uid,w){Ok(i)=>i,Err(x)=>{println!("(uid {uid}: {})",es(x));continue}};
     loop{match it.try_next(){Ok(Some(x))=>o.add(iso(x.start().as_second()),"?",if x.start()!=x.key(){"moved"}else{""}),Ok(None)=>break,Err(x)=>return Err(es(x))}}}}
 "caldata"=>{use caldata::{IcalObjectParser,CalendarInnerData,types::CalDateOrDateTime};
   for c in IcalObjectParser::from_slice(raw.as_bytes()){let c=c.map_err(es)?;let Some(c)=c.expand_recurrence(Some(f),Some(t),3000) else{println!("(expand_recurrence returned None)");continue};
     if let CalendarInnerData::Event(m,ov)=c.inner{for e in std::iter::once(m).chain(ov){let date=matches!(e.dtstart.0,CalDateOrDateTime::Date(_));let s=e.dtstart.0.utc();let n=e.get_effective_duration().map(|d|s+d);
       if s>=t||n.unwrap_or(s)<f{continue}
       let d=|x:DateTime<Utc>|if date{iso(x.timestamp())[..10].to_string()}else{iso(x.timestamp())};
       let st=e.other_properties.iter().find(|p|p.name=="STATUS").map(|p|format!(":{}",p.value)).unwrap_or_default();
       o.add(d(s),n.map(d).unwrap_or("?".into()),&format!("{}{st}",e.summary.as_ref().map(|s|s.0.clone()).unwrap_or_default()));}}}}
 "davbay"=>{let c=davbay::ical::ICalendar::parse(raw).map_err(es)?;
   for x in c.expand_events(Some(f),Some(t)){o.add(iso(x.start.timestamp()),iso(x.end.timestamp()),&format!("{}{}",if x.recurrence_id.is_some_and(|r|r!=x.start){"moved"}else{""},if x.cancelled{":CANCELLED"}else{""}));}}
 "davbaybusy"=>{let c=davbay::ical::ICalendar::parse(raw).map_err(es)?;for b in davbay::ical::compute_busy_intervals(&[c],f,t){o.add(iso(b.start.timestamp()),iso(b.end.timestamp()),&format!("{:?}",b.kind));}}
 "sabrebusy"=>{use laravel_rust_vobject_core::{*,freebusy::FreeBusyGenerator};use jiff1::Timestamp;let c=Reader::read(raw,ReadOptions::NONE,Charset::Utf8).map_err(es)?;let u=jiff1::tz::TimeZone::UTC;let z=|s|Timestamp::from_second(s).unwrap().to_zoned_datetime(u.clone());
   let r=FreeBusyGenerator::new(Some(z(fs)),Some(z(ts)),vec![c],Some(u.clone()),Limits::default()).map_err(es)?.get_result().map_err(es)?;for l in Writer::write(&r).lines().filter(|l|l.starts_with("FREEBUSY")){println!("{l}");}}
 "occur"=>{use occur::sets::*;let mut l=lines(raw);let vt=raw.replace("\r\n","\n");if let (Some(a),Some(b))=(vt.find("BEGIN:VTIMEZONE"),vt.find("END:VTIMEZONE")){let mut n:Vec<String>=vt[a..b+13].lines().map(|x|x.into()).collect();n.extend(l);l=n;}
   let mut s=RecurrenceSet::parse_with(&l.join("\r\n"),&occur::options::Options::default().with_calendars(std::sync::Arc::new(occur_icu::IcuCalendars::new()))).map_err(|e|e.to_string())?;
   for b in vt.split("BEGIN:VEVENT\n").skip(2){let g=|k:&str|b.lines().find(|l|l.split([':',';']).next()==Some(k));
     let Some(r)=g("RECURRENCE-ID") else{continue};let fut=r.contains("THISANDFUTURE");let rid=parse_dtstart(&r.replace("RECURRENCE-ID","DTSTART").replace(";RANGE=THISANDFUTURE","")).map_err(|e|e.to_string())?;
     let st=parse_dtstart(g("DTSTART").unwrap()).map_err(|e|e.to_string())?;
     let ov=if b.contains("STATUS:CANCELLED"){Override::cancelled(rid)}else{Override::new(rid,st,if fut{Range::ThisAndFuture}else{Range::ThisInstance})};s=s.with_override(ov).map_err(|e|e.to_string())?;}
   let mut n=0;for x in s.iter().map_err(|e|e.to_string())?{n+=1;if n>2000{break}
     let (k,d)=match &x{occur::Occurrence::Date(d)=>(d.to_string(),true),occur::Occurrence::Floating(d)=>(format!("{d}(floating)"),true),_=>(iso(x.key()),false)};
     if x.key()>=ts{break}if x.key()<fs{continue}let _=d;o.add(k,"?","");}}
 _=>return Err("unknown engine".into())}
 Ok(())}
