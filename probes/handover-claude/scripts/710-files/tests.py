import re,glob,collections
pat={"skipped-include cause or answer":r"skipped-include-of|skipped_include|limit open_configuration|SKIPPED_INCLUDE","unwitnessed / pattern residue":r"unwitnessed|pattern_accepted|changed set|patterns\.|pattern_residue","state pinned":r"closed_world"}
for g in ("crates/slip_cli/tests/**/*.rs","crates/slip_refactor/tests/**/*.rs","xtask/tests/**/*.rs"):
    for k,p in pat.items():
        c=collections.Counter()
        for f in glob.glob(g,recursive=True):
            t=open(f).read()
            for m in re.finditer(r"#\[test\]\n(?:#\[[^\n]*\n)*fn (\w+)\(\)[^{]*\{(.*?)\n\}\n",t,re.S):
                if re.search(p,m[2]) and "closed-world" not in m[2]: c[f.split("tests/",1)[1]]+=1
        print(g.split("/")[1] if g[0]=="c" else "xtask",k,sum(c.values()),dict(c))
t=0
for f in glob.glob("crates/slip_cli/tests/**/*.rs",recursive=True): t+=len(re.findall(r"#\[test\]",open(f).read()))
print("tests in slip_cli/tests:",t)
