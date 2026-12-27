#!/bin/bash
# runset.sh <slip> <label> <mode flags> <names...>
S=$1; L=$2; M=$3; shift 3; W=$BUILD/604-scratch/set/w-$L; mkdir -p $W; find $W -mindepth 1 -delete; cd $W; mkdir rounds
python3 - "$@" <<'P'
import json,sys,subprocess,shlex,os
d=json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json'))
d=[e for e in d if any(n in e['file'] for n in sys.argv[1:])]
json.dump(d,open('compile_commands.json','w'))
fs=set()
for e in d:
    a=shlex.split(e['command']); i=a.index('-o'); a=a[:i]+a[i+2:]; a.remove('-c')
    o=subprocess.run(a+['-M'],cwd=e['directory'],capture_output=True,text=True).stdout
    for f in o.replace('\\\n',' ').split()[1:]:
        f=os.path.realpath(os.path.join(e['directory'],f))
        if f.startswith(('$BUILD/corpus/llvm/src/','$BUILD/corpus/llvm$BUILD/include/')): fs.add(f)
open('owned','w').write('\n'.join('--owned\n'+f for f in sorted(fs)))
print(len(d),'units',len(fs),'owned')
P
SLIP_HARNESS=1 /usr/bin/time -v $S migrate run --from llvm --to mason -j 12 --rounds-dir rounds $M --db compile_commands.json $(cat owned) --store store --summary s.json --relative-to $BUILD/corpus/llvm --patch p --vfs v.json > out.txt 2> err.txt; echo "exit $?"
