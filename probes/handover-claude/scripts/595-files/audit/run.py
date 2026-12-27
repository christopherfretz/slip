import json,shlex,subprocess,sys
d=json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json'))
mode=sys.argv[1]
for w in sys.argv[2:]:
  e=[x for x in d if x['file'].endswith(w)][0]
  a=shlex.split(e['command'])
  o=a.index('-o'); del a[o:o+2]
  r=subprocess.run(['$BUILD/target/595/release/audit595',mode,e['directory']]+a,capture_output=True,text=True)
  print('=====',w); print(r.stdout); print(r.stderr[-1500:])
