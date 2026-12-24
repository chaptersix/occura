import {createRequire} from 'module'; import fs from 'fs';
const [,,eng,path,frm,to,root]=process.argv;
const req=createRequire(root+(eng==='rschedule'?'/js2/':'/js/')+'package.json');
const imp=async n=>import('file://'+req.resolve(n));
const raw=fs.readFileSync(path,'utf8'); const F=new Date(frm),T=new Date(to);
const out=[]; const iso=d=>d==null?'?':new Date(+d).toISOString().replace(/:00\.000Z$/,'Z').replace('.000Z','Z');
const add=(s,e,t)=>out.push(`${s}/${e}${t?'#'+t:''}`);
const note=s=>console.log('('+s+')');
const lines=()=>{const v=raw.replace(/\r?\n[ \t]/g,'').split(/BEGIN:VEVENT\r?\n/)[1].split('END:VEVENT')[0].split(/\r?\n/);return v.filter(l=>/^(DTSTART|RRULE|RDATE|EXDATE|EXRULE)[;:]/.test(l));};
const zi=z=>z.toString?iso(z.epochMilliseconds):'?';
const E={
 async icaljs(){const I=(await imp('ical.js')).default; 
  const tl=req('timezones-ical-library'); const v=tl.tzlib_get_ical_block('America/New_York')[0];
  I.TimezoneService.register('America/New_York',new I.Timezone(new I.Component(I.parse('BEGIN:VCALENDAR\r\n'+v.replace(/\r?\n/g,'\r\n')+'\r\nEND:VCALENDAR')).getFirstSubcomponent('vtimezone')));
  const c=new I.Component(I.parse(raw)); const evs=c.getAllSubcomponents('vevent').map(x=>new I.Event(x));
  const f=t=>t.isDate?t.toString():(t.zone===I.Timezone.localTimezone?t.toString().slice(0,16)+'(floating)':iso(t.toJSDate()));
  for(const e of evs){ if(e.isRecurrenceException())continue;
   for(const x of evs) if(x!==e&&x.isRecurrenceException()&&x.uid===e.uid) e.relateException(x);
   const tag=i=>i.summary+(i.component.getFirstPropertyValue('status')?':'+i.component.getFirstPropertyValue('status'):'');
   if(!e.isRecurring()){ if(e.startDate.toJSDate()<T&&e.endDate.toJSDate()>F) add(f(e.startDate),f(e.endDate),tag(e)); continue;}
   const it=e.iterator(); let n,k=0; while((n=it.next())&&k++<2e9){const d=e.getOccurrenceDetails(n); if(n.toJSDate()>=T)break; if(d.startDate.toJSDate()<T&&d.endDate.toJSDate()>F) add(f(d.startDate),f(d.endDate),tag(d.item)); if(out.length>50)break;}
  }},
 async icalexpander(){const X=req('ical-expander'); const x=new X({ics:raw,maxIterations:1000}); const r=x.between(F,T); const f=t=>t.isDate?t.toString():iso(t.toJSDate())+(t.zone&&t.zone.tzid==='floating'?'(floating)':'');
  for(const e of r.events)add(f(e.startDate),f(e.endDate),e.summary+(e.component.getFirstPropertyValue('status')?':'+e.component.getFirstPropertyValue('status'):'')); for(const o of r.occurrences)add(f(o.startDate),f(o.endDate),o.item.summary);},
 async gjsify(){const X=await imp('@gjsify/recurrence'); const r=X.expand(raw,{from:frm,to}); for(const o of r.occurrences)add(o.start.replace(/:00Z$/,'Z').replace(/:00$/,''),o.end.replace(/:00Z$/,'Z').replace(/:00$/,'')+(o.floating?'(floating)':''),o.summary); if(r.unresolvedZones.length)note('unresolvedZones '+r.unresolvedZones); if(r.cuts.length)note('cuts '+JSON.stringify(r.cuts));},
 async rrulejs(){const {rrulestr}=req('rrule'); const r=rrulestr(lines().join('\n'),{forceset:true}); const l=r.between(F,T,true); for(const d of l)add(iso(d),'?');},
 async nodeical(){const X=(await imp('node-ical')).default; const d=X.sync.parseICS(raw); for(const e of Object.values(d)){if(e.type!=='VEVENT')continue; for(const i of X.expandRecurringEvent(e,{from:F,to:T,expandOngoing:true})){ const f=x=>i.isFullDay?`${x.getFullYear()}-${String(x.getMonth()+1).padStart(2,'0')}-${String(x.getDate()).padStart(2,'0')}`:iso(x); add(f(i.start),f(i.end),i.summary+(i.event.status?':'+i.event.status:''));}}},
 async rruletemporal(){const {RRuleTemporal}=await imp('rrule-temporal'); const r=new RRuleTemporal({rruleString:lines().join('\n')}); for(const d of r.between(F,T,true))add(zi(d),'?');},
 async rruletemporalstrict(){const {RRuleTemporal}=await imp('rrule-temporal'); const r=new RRuleTemporal({rruleString:lines().join('\n'),strict:true}); for(const d of r.between(F,T,true))add(zi(d),'?');},
 async rrulenet(){const {Recurrence}=await imp('@rrulenet/recurrence'); const r=Recurrence.parse({rruleString:lines().join('\n')}); for(const d of r.between(F,T,true))add(zi(d),'?');},
 async rrulets(){const X=await import('file://'+root+'/js/node_modules/rrule-ts/dist/index.js'); const P=(await imp('temporal-polyfill')).Temporal; X.setTemporal(P); const L=lines(); if(L.some(l=>/^(EX|RDATE)/.test(l)))note('parse() has no RDATE/EXDATE; only RRULE used'); const r=X.parse(L.filter(l=>/^(DTSTART|RRULE)/.test(l)).join('\n')); if(!r.ok)throw Error('parse: '+JSON.stringify(r.error??r.errors)); const l=X.expand(r.value,{limit:1000}); for(const d of l){const s=d.epochMilliseconds!==undefined?zi(d):d.toString(); if(s>=frm.slice(0,16)&&s<to.slice(0,16))add(s,'?');}},
 async rrulerust(){const X=await imp('rrule-rust'); const r=X.RRuleSet.fromString(lines().join('\n')); const l=r.all(200); const n=x=>`${x.year}-${String(x.month).padStart(2,'0')}-${String(x.day).padStart(2,'0')}`+(x.time?`T${String(x.time.hour).padStart(2,'0')}:${String(x.time.minute).padStart(2,'0')}${x.time.utc?'Z':'(local '+(r.tzid)+')'}`:''); for(const d of l){let q;try{q=d.time?iso(d.toTimestamp()):n(d)}catch(e){q=n(d)} if(q<to&&q>=frm.slice(0,10))add(q,'?');}},
 async icalendarevents(){const X=await imp('icalendar-events'); const L=await imp('luxon'); const r=new X.ICalendarEvents(raw,L.Interval.fromDateTimes(L.DateTime.fromJSDate(F),L.DateTime.fromJSDate(T)),{withEvent:true}); for(const e of r.events){const s=e.dtstart??e.start,n=e.dtend??e.end; add(e.allday||e.allDay?s.toISODate():iso(s.toMillis()),e.allday||e.allDay?n.toISODate():iso(n.toMillis()),e.summary+(e.status?':'+e.status:''));}},
 async procedures(){const X=await imp('@procedures/ics'); for(const o of X.calendarOccurrences(X.parseIcs(raw),{from:frm,to}))add(o.start.replace(':00Z','Z'),o.end.replace(':00Z','Z'),o.summary+(o.allDay?':allDay':''));},
 async sdxc(){const X=await imp('@sdxc/icalendar'); const Y=await imp('@sdxc/icalendar/rrule'); const p=X.parse(raw); if(!(p.data))throw p.error; if(p.data.warnings.length)note(p.data.warnings.join('; ').slice(0,200)); const r=Y.calendarOccurrences(p.data.calendar,{from:+F,to:+T}); if(!r.data)throw r.error; for(const o of r.data)add(iso(o.start),iso(o.end),o.event.summary+(o.event.status?':'+o.event.status:''));},
 async rschedule(){req('@rschedule/luxon-date-adapter/setup'); const {VEvent}=req('@rschedule/ical-tools'); const un=raw.replace(/\r\n[ \t]/g,''); const bl=un.match(/BEGIN:VEVENT[\s\S]*?END:VEVENT/g); note('each VEVENT passed alone, LF line ends'); for(const b of bl){for(const v of VEvent.fromICal(b.replace(/\r\n/g,'\n'))){let k=0;for(const o of v.occurrences({take:60})){const d=o.date??o; const s=+(d.valueOf()); const u=o.duration; add(iso(s),o.end?iso(+o.end.valueOf()):(typeof u==='number'?iso(s+u):'?'));}}}},
};
try{await E[eng](); const l=out.sort(); if(l.length>8)console.log(`(${l.length}${l.length>50?'+':''} results) `+l.slice(0,4).join(' ')+' ...'); else console.log(l.join(' ')||'(none)');}
catch(e){console.log('ERROR '+(e&&e.name)+': '+String(e&&e.message).slice(0,240).replace(/\n/g,' '));process.exit(3);}
