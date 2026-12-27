# BOTH units in the database, but the one that knows acme::Module is not verified for a reason of its own (nothing to do with Module)
import os; src=open(os.path.dirname(os.path.abspath(__file__))+'/c.py').read(); exec(src[:src.index("J=[(n,m)")])
B=P['class'][1]; P={
 'reader-pending':(12,{**B,'b.cpp':'#define Y_H 1\n'+B['b.cpp'],'dep/dep.h':B['dep/dep.h']+'#ifndef Y_H\n#include "nested.h"\n#endif\n','dep/nested.h':'// dependency\n'},[]),
 'reader-pending-twin':(12,{**B,'b.cpp':'#define Y_H 1\n'+B['b.cpp'],'dep/dep.h':B['dep/dep.h']},[]),
 'reader-missing-header':(12,{**B,'b.cpp':'#if !defined(__GNUC__) || __GNUC__ < 100\n#endif\n'+B['b.cpp']+'#ifdef __clang_analyzer__\n#include "missing.h"\n#endif\n'},[]),
 'reader-kiln-error':(12,{**B,'b.cpp':B['b.cpp']+'#ifdef BAD\nint broken = nothing;\n#endif\n'},[]),
}
J=[(n,m) for n in P for m in MODE]
# the last one: a command whose front-end parse fails (-DBAD in the database only), the build itself is right
_dump=json.dump
def dump(c,f):
  if 'reader-kiln-error' in c[0]['directory']:
    for x in c:
      if x['file'].endswith('b.cpp'): x['arguments'].insert(1,'-DBAD')
  _dump(c,f)
json.dump=dump
with ThreadPoolExecutor(8) as ex:
  for o in ex.map(go,J): print(o,flush=True)
for n in P:
  q=json.load(open(f'{R}/{n}-eng/q')); print(n,'closed_world',q.get('closed_world'),'frozen',q.get('frozen_observers'),'| last lines:',open(f'{R}/{n}-eng/out').read()[-420:].replace('\n',' / '))
