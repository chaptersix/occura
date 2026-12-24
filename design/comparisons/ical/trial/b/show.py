import sys,re,glob,os
B=sys.argv[1]; pat=re.compile(sys.argv[2]); skip=set((sys.argv[3] if len(sys.argv)>3 else "").split(","))
for l in open(B+"/cases/index.tsv"):
    c=l.split("\t")[0]
    if not pat.match(c): continue
    print("###",c); by={}
    for f in sorted(glob.glob(f"{B}/out/raw/{c}.*")):
        n=f.rsplit(".",1)[1]
        if n in skip: continue
        t=open(f,errors="replace").read().strip().replace("\n"," ~ ")
        t=re.sub(r"2024(\d{4})T(\d{4})00Z?",r"\1T\2",t); t=re.sub(r"(20\d{6})T(\d{4})00Z?",r"\1T\2",t)
        t=t.replace("[master]","").replace("[master ]","").replace(" instances","").replace(" parse errors","err").replace("tz=America/New_York","NY")
        t=re.sub(r"^(perevent|events|rule|group|occ|sched|set|expand): ","",t)
        by.setdefault(t[:700],[]).append(n)
    for t,n in by.items(): print("  ",",".join(n),"|",t)
