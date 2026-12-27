"""Wrong at WP-609's gate, both modes: the changed entity is only the argument of a specialisation, and its operand has no written-reference row."""
from progs_gate2 import cap,P as _P,TI
_P.clear(); P=_P
T='template<std::meta::info R> struct Tag { static int *id() { static int n; return &n; } };\n'
O={'function':('df','inline int df() { return 1; }'),'variable':('dv','inline int dv = 1;'),'enumerator':('denu','enum { denu = 1 };'),'template':('DT','template<class T> struct DT { };'),'namespace':('dn','namespace dn { }'),'concept':('DC','template<class T> concept DC = true;'),'member':('S::a','struct S { int a; };')}
for k,(n,d) in O.items():
    cap('k-'+k,'return Tag<^^%s>::id() == Tag<^^ ::%s>::id() ? 7 : 50;'%(n,n),pre=T,dep='#pragma once\nnamespace mason { %s }\n%s\n'%(d,d),use='^^'+n)
# a registry as real code writes it: the counter of an event, read elsewhere by the global name
cap('k-registry','hits<^^on_open>++; return ::read_open();',pre='template<std::meta::info Event> int hits = 0;\ninline int read_open() { return hits<^^on_open> == 1 ? 7 : 50; }\n',dep='#pragma once\nnamespace mason { void on_open(); }\nvoid on_open();\n',use='{ hits<^^on_open',right='{ hits<^^::on_open')
P['k-registry']['right']=[('m.cpp','{ hits<^^on_open>++','{ hits<^^::on_open>++')]; P['k-registry']['wrong']={}
P['k-registry']['f']['m.cpp']=P['k-registry']['f']['m.cpp'].replace('  int h()',' int h()')
# control: the same, the tag chosen by an ordinary type argument
cap('k-control-type','return TT<Dep>::id() == TT< ::Dep>::id() ? 7 : 50;',pre='template<class T> struct TT { static int *id() { static int n; return &n; } };\n',use='TT<Dep>',right='TT< ::Dep>')
