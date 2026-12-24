// usage: node jscal_engines.mjs B  ; runs all JSCalendar cases on the JS libraries. "local+dur" = library returns objects, not instants
import fs from 'fs'; import {createRequire} from 'module'; import {pathToFileURL} from 'url';
const B=process.argv[2]; const J=B+'/js/node_modules/'; const im=p=>import(pathToFileURL(J+p).href);
const C=JSON.parse(fs.readFileSync(B+'/cases/jscal/cases.json','utf8'));
const iso=v=>{const m=typeof v==='number'?v:v?.epochMilliseconds??(typeof v==='string'?Date.parse(v):+v);return new Date(m).toISOString().replace(':00.000Z','Z')};
const sd=await im('@sdxc/jscalendar/dist/recurrence.js'), sp=await im('@sdxc/jscalendar/dist/index.js'); const zb=await im('@zoobzio/time/.dist/index.mjs');
const req=createRequire(J+'x.js'); const {JsCal}=await import(pathToFileURL(req.resolve('jscalendar-kit')).href);
const a=o=>{const {rule,...r}=structuredClone(o);if(rule)r.recurrenceRules=[rule];return r}, b=o=>{const {rule,...r}=structuredClone(o);if(rule)r.recurrenceRule=rule;return r};
const E={
 sdxc(c){const p=sp.parse(a(c.obj)); if(p.status==='failure'||p.error)throw new Error('parse: '+String(p.error?.message??p.error)+' '+JSON.stringify(p.error?.issues??'').slice(0,160));
  const r=sd.occurrences(p.data,{from:Date.parse(c.from+'Z'),to:Date.parse(c.to+'Z')}); if(r.error)throw r.error; return [...r.data].map(x=>iso(x.start)+'/'+iso(x.end));},
 zoobzio(c){return zb.expand([b(c.obj)],{start:c.from+'Z',end:c.to+'Z'},'UTC').map(f=>iso(f.occurrence.start)+'/'+iso(f.occurrence.end));},
 'jscalendar-kit(js)'(c){const ev=new JsCal.Event(a(c.obj));return [...JsCal.expandRecurrence([ev],{from:new Date(c.from+'Z'),to:new Date(c.to+'Z')})].map(x=>{const d=x.data??x;return d.start+'['+d.timeZone+']+'+d.duration});}
};
const out={};
for(const [n,c] of Object.entries(C)){for(const [e,f] of Object.entries(E)){let s;try{s=f(c).slice(0,12).join(' ')||'(none)'}catch(x){s='ERROR '+String(x).slice(0,260)} (out[n]??={})[e]=s;}}
fs.writeFileSync(B+'/out/jscal_js.json',JSON.stringify(out,null,1));
for(const n in out){console.log('==',n,'\n   EXP',C[n].exp.join(' '));for(const e in out[n])console.log('  ',out[n][e]===C[n].exp.join(' ')?'=':' ',e,':',out[n][e]);}
