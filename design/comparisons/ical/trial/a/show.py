import json,sys,re
B,cf,of=sys.argv[1:4]; pat=sys.argv[4] if len(sys.argv)>4 else ""
cs=json.load(open(f"{B}/cases/{cf}")); o=json.load(open(of))
def verdict(c,s):
    exp=cs[c]["exp"]
    if exp is None: return " "
    if re.search(r"ERROR|EXIT|TIMEOUT|CRASH",s): return "!"
    toks=[t.split("#")[0] for t in s.split() if re.match(r"\d{4}-\d\d-\d\d",t)]
    n=lambda t:t
    e=[t.split("#")[0] for t in exp]
    if sorted(toks)==sorted(e): return "="
    d=lambda t:re.sub(r"T(00|12):00Z?(\(floating\))?","",t) if "T" not in e[0] else t
    if e and "T" not in e[0]: toks=[d(t) for t in toks]
    if sorted(toks)==sorted(e): return "="
    if toks and all(t.endswith("/?") for t in toks):
        return "s" if sorted(t[:-2] for t in toks)==sorted(t.split("/")[0] for t in e) else "X"
    return "X"
if __name__=="__main__":
    for c in o:
        if not re.search(pat,c): continue
        print("==",c,"EXP",cs[c]["exp"] and " ".join(cs[c]["exp"]))
        g={}
        for e,(s,t) in o[c].items(): g.setdefault((verdict(c,s),re.sub(r"2024-","",s)),[]).append(e+(f"({t}s)" if t>3 else ""))
        for (v,s),es in g.items(): print(f" [{v}] {','.join(es)}: {s[:420]}")
