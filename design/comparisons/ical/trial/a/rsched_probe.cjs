const {createRequire}=require('module');const fs=require('fs');const req=createRequire(process.argv[2]+'/js2/package.json');
req('@rschedule/luxon-date-adapter/setup');const {VEvent}=req('@rschedule/ical-tools');
const raw=fs.readFileSync(process.argv[3],'utf8');
try{const v=VEvent.fromICal(raw);console.log('n',v.length);for(const e of v){console.log(String(e.start.toISO?e.start.toISO():e.start), e.hasDuration,e.duration);for(const o of e.occurrences({take:5}))console.log(o.toISO?o.toISO():o,o.duration,o.end&&o.end.toISO());}}catch(e){console.log(e)}
try{const v=VEvent.fromICal(raw.split('\r\n').slice(3,-2).join('\r\n'));console.log('bare n',v.length);for(const e of v){console.log(e.hasDuration,e.duration);for(const o of e.occurrences({take:5}))console.log(Object.keys(o),o.toISO?o.toISO():String(o.date||o),o.duration);}}catch(e){console.log(e)}
