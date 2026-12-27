"""The rest of a failing requirement: known counter-examples to 'after the stop'. ce-*: the probe's two programs as they are."""
import pathlib,stop
D=pathlib.Path('$BUILD/wt/619pr/probes/requirement-after-a-failure')
P={}
for w in('gcc','clang'): P['ce-'+w]=((D/f'rest-{w}/dep.h').read_text(),(D/f'rest-{w}/before.cpp').read_text().replace('#include "dep.h"\n',''))
for n in('rest/eq','rest/arg2','rest/callee-static','rest/cast','rest/decltype-comma','rest/subscript','rest/ret-after-op','rest/noexcept-ret','later/op/simple','later/nested/inner'):
    for o in('friend','start'): P[f'{o}-{n}'.replace('/','-')]=stop.P[f'{o}/{n}']
A=pathlib.Path('$NOTES/619-files/after-the-stop/atom')
for w in('dep','decl','conj'): P['atom-'+w]=((A/(w+'.h')).read_text(),(A/(w+'-legacy.cpp')).read_text().replace(f'#include "{w}.h"\n',''))
