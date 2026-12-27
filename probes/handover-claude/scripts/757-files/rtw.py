# return-type twins: a same-named candidate in the destination; and the split program with Info/kas also held
import sys, run as Rn, split
from kinds import f,TW,R
B=Rn.S+'bin/slip-t3'
def r(dd,**k): return f(R+'0;',ret='std::enable_if_t<detail::Info<X>::value == 4, int>',ddep=dd,**k)
P={'ret-full':r(TW%'template <class V> struct Info { static const int value = 4; };'),
 'ret-diff':r(TW%'template <class V> struct Info { static const int value = 40; };'),
 'ret-fwd':r(TW%'template <class V> struct Info;'),
 'ret-inline':r(TW%'inline namespace v1 { template <class V> struct Info { static const int value = 4; }; }'),
 'ret-shadow':r('namespace legacy { namespace md { namespace acme { struct No {}; } } }\n')}
Rn.BIN=B
for x in ('','a'):
    Rn.env['X757']=x
    for k,v in P.items(): Rn.run('RT%s-%s'%(x,k),*v,stds=('c++20',),modes=['engine'],show=())
Rn.env['X757']=''
s,d,_=split.P['plain']
Rn.run('SH-info',s,d,policy='stay legacy::md::has\nstay legacy::md::detail::Info\n',stds=('c++20',),show=())
Rn.run('SH-group',s,d,policy='stay legacy::md::has\nstay legacy::md::detail::Info\nstay legacy::md::kas\n',stds=('c++20',),show=())
