import re, subprocess, sys, os
src = open(sys.argv[1]).read(); vsrc = open(sys.argv[2]).read(); out = sys.argv[3]
os.makedirs(out, exist_ok=True)
PRE = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n"
lit = r'(WP268_AVAILABILITY_PRE|r#"(?:.|\n)*?"#|"(?:[^"\\]|\\.|\n)*?")'
def val(s):
    if s == 'WP268_AVAILABILITY_PRE': return PRE
    if s.startswith('r#"'): return s[3:-2]
    return s[1:-1].replace('\\"','"').replace('\\n','\n')
cases = []
for m in re.finditer(r'Image \{\s*name: "([^"]+)",\s*args: "([^"]*)",\s*pre: ' + lit + r',\s*post:\s*' + lit + r',\s*\},\s*(?:"((?:[^"\\]|\\.)*)")?', src):
    cases.append((m.group(1), m.group(2), val(m.group(3)), val(m.group(4)), (m.group(5) or '').replace('\\"','"')))
# namespace matrix rows in verify.rs
for m in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)"\s*\)', vsrc[vsrc.index('const WP4307_NAMESPACE_SUBJECTS'):vsrc.index('fn wp268_fr3_wp4370_attribute_subject_matrix')+1500]):
    a = m.group(1).replace('\\"','"'); d = m.group(2).replace('\\"','"')
    post = "namespace acme __attribute__((%s)) { int a() { return 1; } }\nint u() { return acme::a(); }\n" % a
    cases.append(("ns-"+re.sub(r'\W','_',a), "--target=x86_64-unknown-linux-gnu", PRE, post, d))
def cl(args, code, tag, extra):
    p = os.path.join(out, tag + '.cpp'); open(p,'w').write(code)
    r = subprocess.run(['/usr/lib/llvm-19/bin/clang++','-std=c++20']+args.split()+extra+[p,'-o',p+'.o'], capture_output=True, text=True)
    return r.returncode, r.stderr
bad = 0
for name, args, pre, post, d in cases:
    a1,_ = cl(args, pre, name+'.pre', ['-c'])
    b1,e = cl(args, post, name+'.post', ['-fsyntax-only'])
    b2,e2 = cl(args, post, name+'.post', ['-c'])
    errs = [l.split('error: ',1)[1] for l in (e+e2).splitlines() if 'error: ' in l]
    ok = (d in errs) if d else None
    if a1 != 0 or (d and not ok): bad += 1
    print(f"{name}: pre_c={a1} post_syn={b1} post_c={b2} diag_match={ok} first_err={errs[0] if errs else '-'}")
print("cases", len(cases), "bad", bad)
