"""SEARCH against WP-609's gate: wrong images in which no recorded part should differ. Dep/DA/DC..: read-only header, global (7) and mason (50); the text in the moved namespace stays.
Without <meta> where the operators are enough; 'm-' programs use the real <meta> of GCC 16.1."""
from progs_main import INFO,GEN,MAIN
P={}
D='#pragma once\nnamespace mason { struct Dep { int a, b; int k() const { return 50; } }; }\nstruct Dep { int a; int k() const { return 7; } };\n'
def cap(n,body='',inside='',pre='',dep=D,use='^^Dep',right=None,g='@N@::h()',meta=False,hdr=None):
    f={'m.cpp':('#include <meta>\n' if meta else '')+'#include "dep.h"\n'+('' if meta else INFO)+pre+'namespace @N@ { '+inside+(' int h() { '+body+' }' if body else '')+' }\nint g() { return '+g+'; }\n'+MAIN}
    r=right or use.replace('^^','^^::')
    P[n]=dict(f=f,ro={'dep.h':dep},right=[('m.cpp',use,r)],wrong={'captured':[('m.cpp',r,use)]},meta=meta)
# the reflection's VALUE is the only thing that changes
cap('g01-compare-local','constexpr bool b = ^^Dep == ^^ ::Dep; return b ? 7 : 50;')
cap('g02-if-constexpr','if constexpr (^^Dep == ^^ ::Dep) return 7; else return 50;')
cap('g03-static-assert-other','return b;',inside='constexpr int b = ^^Dep == ^^ ::Dep ? 7 : 50;')
cap('g04-consteval-callee','return pick(^^Dep);',pre='consteval int pick(std::meta::info r) { return r == ^^ ::Dep ? 7 : 50; }\n')
cap('g05-default-template-argument','return dt();',inside='template<std::meta::info R = ^^Dep> int dt() { constexpr bool b = R == ^^ ::Dep; return b ? 7 : 50; }')
cap('g06-default-argument','constexpr int n = da(); return n;',inside='consteval int da(std::meta::info r = ^^Dep) { return r == ^^ ::Dep ? 7 : 50; }')
cap('g07-direct-splice','typename [: ^^Dep :] x{}; return x.k();')
cap('g08-array-bound','int a[^^Dep == ^^ ::Dep ? 7 : 50]; return sizeof a / sizeof(int);')
cap('g09-enumerator','return e;',inside='enum { e = ^^Dep == ^^ ::Dep ? 7 : 50 };')
cap('g10-constexpr-info-variable','constexpr int n = r == ^^ ::Dep ? 7 : 50; return n;',inside='constexpr auto r = ^^Dep;')
cap('g11-template-on-value','return tv<^^Dep>();',pre='template<std::meta::info R> int tv() { constexpr bool b = R == ^^ ::Dep; return b ? 7 : 50; }\n')
cap('g12-ordinary-unit-reads-it','return tv<^^Dep>;',pre='template<std::meta::info R> constexpr int tv = R == ^^ ::Dep ? 7 : 50;\n')
cap('g13-requires','if constexpr (requires { requires ^^Dep == ^^ ::Dep; }) return 7; else return 50;')
# other operands
cap('g20-alias','return tv<^^DA>();',pre='struct D7 {}; struct D50 {};\ntemplate<std::meta::info R> int tv() { constexpr bool b = R == ^^ ::DA; return b ? 7 : 50; }\n',dep='#pragma once\nnamespace mason { using DA = int; }\nusing DA = int;\n',use='^^DA')
cap('g21-concept','return tv<^^DC>();',pre='template<std::meta::info R> int tv() { constexpr bool b = R == ^^ ::DC; return b ? 7 : 50; }\n',dep='#pragma once\nnamespace mason { template<class T> concept DC = sizeof(T) == 1; }\ntemplate<class T> concept DC = sizeof(T) == 1;\n',use='^^DC')
cap('g22-data-member','return tv<^^Dep::a>();',pre='template<std::meta::info R> int tv() { constexpr bool b = R == ^^ ::Dep::a; return b ? 7 : 50; }\n',use='^^Dep::a')
cap('g23-function-value','constexpr bool b = ^^df == ^^ ::df; return b ? 7 : 50;',dep='#pragma once\nnamespace mason { inline int df() { return 1; } }\ninline int df() { return 1; }\n',use='^^df')
cap('g24-namespace-value','constexpr bool b = ^^dn == ^^ ::dn; return b ? 7 : 50;',dep='#pragma once\nnamespace mason { namespace dn { } }\nnamespace dn { }\n',use='^^dn')
# the operand in a header read by two units
cap('g30-header-two-units','constexpr bool b = ^^Dep == ^^ ::Dep; return b ? 7 : 50;')
p=P['g30-header-two-units']; p['f']={'t.h':'#pragma once\n#include "dep.h"\n'+INFO+'namespace @N@ { inline int h() { constexpr bool b = ^^Dep == ^^ ::Dep; return b ? 7 : 50; } }\n','m.cpp':'#include "t.h"\nint o();\nint g() { return @N@::h(); }\n'+MAIN,'o.cpp':'#include "t.h"\nint o() { return @N@::h(); }\n'}; p['right']=[('t.h','^^Dep','^^::Dep')]; p['wrong']={'captured':[('t.h','^^::Dep','^^Dep')]}
# queries (real <meta>)
CTX='std::meta::access_context::unchecked()'
cap('m01-size-of','constexpr int n = std::meta::nonstatic_data_members_of(^^Dep, '+CTX+').size(); return n == 1 ? 7 : 50;',meta=True)
cap('m02-consteval-count','return count(^^Dep) == 1 ? 7 : 50;',pre='consteval int count(std::meta::info r) { return std::meta::nonstatic_data_members_of(r, '+CTX+').size(); }\n',meta=True)
cap('m03-gen-count','return cnt<^^Dep> == 1 ? 7 : 50;',pre='template<std::meta::info R> constexpr int cnt = std::meta::nonstatic_data_members_of(R, '+CTX+').size();\n',meta=True)
cap('m04-substitute','constexpr int n = std::meta::extract<int>(std::meta::substitute(^^ ::val, {^^Dep})); return n;',pre='template<class T> constexpr int val = T().k();\n',dep=D.replace('int k()','constexpr int k()'),meta=True)
cap('m05-bases','constexpr int n = std::meta::bases_of(^^Dep, '+CTX+').size(); return n == 1 ? 7 : 50;',dep='#pragma once\nstruct B1 {}; struct B2 {};\nnamespace mason { struct Dep : B1, B2 {}; }\nstruct Dep : B1 {};\n',meta=True)
cap('m06-display-name','return std::meta::display_string_of(^^Dep).size() == 3 ? 7 : 50;',meta=True)
# no operand names what changes: the namespace has more members after the move
DN='#pragma once\nnamespace mason { struct X1 {}; struct X2 {}; }\n'
M='consteval int cnt(std::meta::info ns) { int n = 0; for (auto m : std::meta::members_of(ns, '+CTX+')) n += std::meta::is_type(m); return n; }\n'
P['n01-members-through-parent']=dict(f={'m.cpp':'#include <meta>\n#include "dep.h"\n'+M+'namespace @N@ { struct T {}; }\nint g() { constexpr int n = cnt(std::meta::parent_of(^^@N@::T)); return n == 1 ? 7 : 50; }\n'+MAIN},ro={'dep.h':DN},meta=True)
P['n02-members-of-operand']=dict(f={'m.cpp':'#include <meta>\n#include "dep.h"\n'+M+'namespace @N@ { struct T {}; }\nint g() { constexpr int n = cnt(^^@N@); return n == 1 ? 7 : 50; }\n'+MAIN},ro={'dep.h':DN},meta=True)
P['n03-members-of-inner']=dict(f={'m.cpp':'#include <meta>\n#include "dep.h"\n'+M+'namespace @N@ { namespace in { struct T {}; } int h() { constexpr int n = cnt(^^in); return n == 1 ? 7 : 50; } }\nint g() { return @N@::h(); }\n'+MAIN},ro={'dep.h':DN.replace('namespace mason {','namespace mason { namespace in {').replace('}; }\n','}; } }\n')},meta=True)
P['n04-gen-over-parent']=dict(f={'m.cpp':'#include <meta>\n#include "dep.h"\n'+M+'template<std::meta::info R> struct Gen { static constexpr int n = cnt(std::meta::parent_of(R)); int go() { return n == 1 ? 7 : 50; } };\nnamespace @N@ { struct T {}; }\nint g() { return Gen<^^@N@::T>().go(); }\n'+MAIN},ro={'dep.h':DN},meta=True)
