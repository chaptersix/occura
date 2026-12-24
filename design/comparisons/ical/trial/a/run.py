# usage: run.py B cases.json outfile [only-engine,...] ; runs every case x engine in its own process, timeout 20 s
import json,subprocess,sys,os,time
B,cf,of=sys.argv[1:4]; only=sys.argv[4].split(",") if len(sys.argv)>4 and sys.argv[4] else None
cases=json.load(open(f"{B}/cases/{cf}"))
RS=["calcard","calcardnext","icalrs","kernoid","sabreport","davbay","caldata","ical_rust","icalkit","icalendar","rrule","rrule2","occur"]
eng=[("py",e,f"{B}/py/v4/bin/python") for e in ["rie","ical","khal","dateutil"]]+[("py","icalevents",f"{B}/py/venv-old29/bin/python"),("py","ics",f"{B}/py/vics/bin/python")]
eng+=[("js",e,"node") for e in ["icaljs","icalexpander","gjsify","nodeical","sdxc","icalendarevents","procedures","rschedule","rrulejs","rruletemporal","rrulenet","rrulets","rrulerust"]]+[("rs",e,f"{B}/rs/target/release/rs_engines") for e in RS]
if only: eng=[x for x in eng if x[1] in only]
from concurrent.futures import ThreadPoolExecutor
env=dict(os.environ); env["TZ"]=os.environ.get("XTZ","UTC"); env["RUST_BACKTRACE"]="0"
def one(a):
    c,(k,e,b)=a; w=cases[c]; f=f"{B}/cases/{c}.ics"
    cmd={"py":[b,"-I",f"{B}/scripts/py_engines.py",e,f,w["from"],w["to"]],"js":[b,f"{B}/scripts/js_engines.mjs",e,f,w["from"],w["to"],B],"rs":[b,e,f,w["from"],w["to"]]}[k]
    cmd=["bash","-c","ulimit -v 6000000 2>/dev/null; exec \"$@\"","_"]+cmd if k!="js" else cmd
    t=time.time()
    try:
        r=subprocess.run(cmd,capture_output=True,timeout=20,env=env,cwd=f"{B}/out")
        so=r.stdout.decode(errors="replace").strip(); se=r.stderr.decode(errors="replace").strip()
        if r.returncode not in(0,3) or (not so): so=(so+" " if so else "")+f"EXIT {r.returncode}: "+(se.splitlines()[-1] if se else "")[-230:]
        if r.returncode==134 or "panicked" in se or r.returncode<0: so+=" [CRASH "+" ".join(se.splitlines()[:2])[:200]+"]"
    except subprocess.TimeoutExpired: so="TIMEOUT >20s"
    return c,e,so.replace("\n"," | "),round(time.time()-t,2)
with ThreadPoolExecutor(4) as p: res=list(p.map(one,[(c,x) for c in cases for x in eng]))
out={}
if only and os.path.exists(of): out=json.load(open(of))
for c,e,s,t in res: out.setdefault(c,{})[e]=[s,t]
json.dump(out,open(of,"w"),indent=1)
