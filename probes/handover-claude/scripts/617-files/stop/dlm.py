"""dlm.py: the linked-library program through migrate run, main / (a) / (c), both modes; and with the name in a macro argument."""
import sys; sys.argv=['x']; sys.path.insert(0,'$BUILD/617-scratch'); import json,shutil,subprocess,pathlib,ord2 as o
W=pathlib.Path('$BUILD/617-scratch/dlm'); shutil.rmtree(W,ignore_errors=True)
B={'main':'$BUILD/target/main-48cf25e600/release/slip','a':'$BUILD/617-scratch/slip-u2','c':'$BUILD/617-scratch/slip-u4'}
E='namespace %s { inline int f() { return v(); } }\nint main() { return legacy::f(); }\n'; S='#define STR_(x) #x\n#define STR(x) STR_(x)\n'
P={'macro':'#define NS legacy\n'+S+'#pragma comment(lib, STR(NS))\nextern "C" int v();\n'+E%'NS',
'argument':S+'#pragma comment(lib, STR(legacy))\nextern "C" int v();\n'+E%'legacy',
'pragma-in-argument':S+'#define LIB(x) _Pragma(STR(comment(lib, #x))) int g() { return x::k; }\nextern "C" int v();\nnamespace legacy { const int k = 0; }\nLIB(legacy)\n'+E%'legacy',
'right':'#pragma comment(lib, "legacy")\nextern "C" int v();\n'+E%'legacy'}
for n,t in P.items():
  for std in('c++20','c++23'):
    for m in('ord','lad'):
      out=[]
      for tag,slip in B.items():
        w=W/f'{n}-{std}-{m}-{tag}'; (w/'s').mkdir(parents=True); (w/'s/m.cpp').write_text(t)
        for l,v in(('legacy',7),('acme',50)): (w/f'{l}.c').write_text(f'int v(void) {{ return {v}; }}\n'); o.sh(['clang-19','-c',f'{l}.c'],w); o.sh(['ar','rcs',f'lib{l}.a',f'{l}.o'],w)
        (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-c','m.cpp']}]))
        def val(d): q=o.sh(['clang++-19','-std='+std,'-w','-fuse-ld=lld','-L.',f'{d}/m.cpp','-o','x'],w); return 'NB '+q.stderr[:150] if q.returncode else str(o.sh([w/'x'],w).returncode)
        q=o.sh([slip,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders'] if m=='lad' else [])],w)
        p=(w/'p').read_text() if (w/'p').exists() else ''; r='nothing'
        if p.strip(): shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d',w/'i'],input=p,text=True); r='PUB '+val('i')
        if tag=='main': out.append(val('s'))
        j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}
        rj=[(z,y.get('findings'),y.get('causes')) for x in j.get('rounds',[])[:1] for z in('rejected','published_not_verified') for y in (x.get('publication') or {}).get(z,[])]
        out.append(f'{tag}: {r} {rj} {q.stderr[-150:] if q.returncode else ""}')
      print(n,std,m,' || '.join(out),flush=True)
