B=['$BUILD/target/595/release/probe595','-t']
import json,shlex,subprocess,sys
d=json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json'))
want=sys.argv[1:]
for w in want:
  e=[x for x in d if x['file'].endswith(w)][0]
  a=shlex.split(e['command'])[1:]
  o=a.index('-o'); del a[o:o+2]
  a=['-fsyntax-only' if x=='-c' else x for x in a]
  r=subprocess.run([*B,'-C',e['directory']]+a,capture_output=True,text=True)
  print('=====',w); print(r.stdout); print(r.stderr[-600:])
