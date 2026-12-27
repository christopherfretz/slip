import json,os,pathlib,re,subprocess,shutil
W=pathlib.Path('$BUILD/619-scratch/w571/od/alg'); B='$BUILD/619-scratch/a/slip-od'
S="#include <algorithm>\nnamespace legacy { struct E { int v; }; inline int f(const E& e) { return e.v; } }\nint main() { return legacy::f(legacy::E{7}); }\n"
base={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS')}; base['SLIP_HARNESS']='1'
def sh(c,cwd,env): p=subprocess.run(['nice','-n','10',*map(str,c)],cwd=cwd,capture_output=True,text=True,errors='replace',env=env); return p.stdout+p.stderr
for lib in(13,14):
  for std in('c++20','c++23'):
    for lvl in(19,22):
      for mut in('','alias'):
        if mut and lvl==19: continue
        w=W/f'{lib}-{std[3:]}-{lvl}-{mut or "none"}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); (w/'post').mkdir()
        (w/'s/m.cpp').write_text(S); (w/'post/m.cpp').write_text(S.replace('legacy','acme')); (w/'rule').write_text('relocate legacy => :: acme\n')
        (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,f'-fclang-compat={lvl}',f'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/{lib}','-c','m.cpp']}]))
        env=dict(base,ZZ_ODP='1',**({'ZZ_OD':mut} if mut else {}))
        pl=re.search(r'^plan (\S+)',sh([B,'plan','-j','1','--db','cdb.json','--store','st'],w,env),re.M).group(1)
        o=sh([B,'parse','-j','1','--plan',pl,'--store','st'],w,env); (w/'parse.txt').write_text(o)
        img=['--root',w/'s','--post',w/'post']
        sh([B,'declare','--plan',pl,'--store','st','--from','rule','--out','d','--owned','s',*img],w,env)
        sh([B,'verify','-j','1','--plan',pl,'--store','st',*img,'--declared','d','--report','r.json','--findings','100'],w,env)
        r=json.loads((w/'r.json').read_text()); by={q['observer'] for q in r.get('verified_by_outcome') or []}; nv=r.get('not_verified') or []
        u=sh([B,'units','--plan',pl,'--store','st','--fields'],w,env); (w/'u.txt').write_text(u)
        al=o+u
        print(lib,std,lvl,mut or '-', 'accepted' if all(q['observer'] in by for q in nv) else 'refused',[(g['kind'],g.get('cause'),g.get('unit','') or g.get('name','')) for g in r['findings']['groups'] if 'spelling' in str(g.get('cause'))][:4],
          'marked type roots:',len(re.findall(r'ZZ kind=\w+ order_dependent=true',al)),re.findall(r'ZZ kind=(\w+) order_dependent=true',al)[:3],'no_spelling(marked):',re.findall(r'ZZ no_spelling site=(\S+) marked=true',al)[:3],flush=True)
