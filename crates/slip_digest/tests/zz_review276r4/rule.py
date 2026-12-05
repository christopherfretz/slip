import sys, re, collections
TMPL = {"MemberClass","OutOfClass","NestedPartial","MemberVar","MemberVarOut","NestedPartialVar","NestedPartialClassOut","NestedPartialVarOut","NtInTmpl","NtInTmplClassOut","NtInTmplVar","NtInTmplVarOut","TmplInNt","TmplInNtClassOut","TmplInNtVar","TmplInNtVarOut"}
CONC = {"Global","Var","Qualified","InlineNs","AnonNs","ExternCpp","NonTemplateHost","NonTemplateVar","ExplicitSpecClassOut","ExplicitSpecHost","ExplicitSpecVar","ExplicitSpecVarOut","LocalUse","NtInNt","NtInNtClassOut","NtInNtVar","NtInNtVarOut","NtOutClass","NtOutVar"}
FIVE = {"Plain","EnableIf","BoxArg","TwoOps","Pack"}
ALWAYS_V = {"Plain","PartialQualifier","TypenameOnly","OpenBracket"}
ALWAYS_M = {"WholeType","WholeTypeObj"}
V="(Verified,0,0)"; M="(Mismatch,0,1)"
lines=[l.split() for l in open(sys.argv[1]) if l.strip()]
bad=[]; per=collections.Counter(); other=collections.defaultdict(lambda: collections.defaultdict(set))
for name,out in lines:
    h,w,f=name.split("-")
    t = True if h in TMPL else False if h in CONC else None
    assert t is not None, h
    per[out]+=1
    if w in FIVE:
        pred = V if f in ALWAYS_V else M if f in ALWAYS_M else (M if t else V)
        if pred!=out: bad.append((name,out,pred))
    else:
        other[(w,f)][t].add(out)
print("cells",len(lines),dict(per))
print("five-wrapper mispredictions",len(bad))
for b in bad: print(" ",*b)
for (w,f),d in sorted(other.items()):
    print(w,f,"tmpl:",sorted(d.get(True,[])),"conc:",sorted(d.get(False,[])))
