"""The FORMS and CONCEPT programs of the permanent tests, one program each, for go.py."""
import re
T='$BUILD/wt/577/crates/slip_cli/tests/migrate_run/wp577_outside_specialization.rs'
def unq(s): return re.sub(r'\\\n\s*','',s).replace('\\n','\n').replace('\\"','"').replace('\\\\','\\')
s=open(T).read()
STR=r'"((?:[^"\\]|\\.|\\\n)*)"'
hs=s[s.index('const HEADERS'):s.index('const FORMS:')]
H={unq(a):unq(b) for a,b in re.findall(r'\(\s*'+STR+r',\s*'+STR+r',?\s*\)',hs,re.S)}
F={}
for n,v,t in re.findall(r'moves\(\s*'+STR+r',\s*(\d+),\s*'+STR+r',?\s*\)',s,re.S):
    F['form_'+n]=dict(H,**{'m.cpp':unq(t).replace('@','7')+f'\nint main() {{ return t7(); }}\n'},_v=int(v))
