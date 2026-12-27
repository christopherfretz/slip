import json,os,pathlib,shutil,subprocess
T='namespace legacy { enum class E { a = 3 }; } namespace legacy { using enum E; int f() { return int(a); } }\nint main() { return legacy::f(); }\n'
for tag,slip in (('main','$BUILD/569-scratch/slip-567'),):
 for std in('20','23'):
  for mode in([],['--site-ladders']):
   for nl in(0,1):
    d=pathlib.Path(f'ue/{tag}{std}{len(mode)}{nl}').resolve(); shutil.rmtree(d,ignore_errors=True); s=d/'src'; s.mkdir(parents=True)
    (s/'m.cpp').write_text(T.replace('} namespace legacy { using','}\nnamespace legacy { using') if nl else T)
    c=s/'compile_commands.json'; c.write_text(json.dumps([{"directory":str(s),"file":str(s/'m.cpp'),"arguments":["/usr/bin/clang++-19",f"-std=c++{std}","-c",str(s/'m.cpp')]}]))
    p=subprocess.run([slip,'migrate','run','--from','legacy','--to','acme','-j','1','--db',c,'--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--relative-to',s,*mode],capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'),timeout=900)
    S=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
    print(tag,std,'lad' if mode else 'ord','two lines' if nl else 'one line',p.returncode,S.get('stop_reason'),S.get('movers'),(p.stderr.strip().splitlines() or [''])[-1][:200],flush=True)
