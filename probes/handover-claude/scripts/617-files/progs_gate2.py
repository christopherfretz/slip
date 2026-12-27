"""Second search against WP-609's gate: the changed entity is used only through the splice, so no declaration, member or value of it should be recorded. Then the harmless side (price)."""
from progs_main import INFO,GEN,MAIN
P={}
D='#pragma once\nnamespace mason { struct Dep { int a = 50; }; }\nstruct Dep { int a = 7; };\n'
TI='#include <typeinfo>\n'
def cap(n,body,inside='',pre='',dep=D,use='^^Dep',right=None,g='@N@::h()',meta=False,inc=''):
    f={'m.cpp':inc+('#include <meta>\n' if meta else '')+'#include "dep.h"\n'+('' if meta else INFO)+pre+'namespace @N@ { '+inside+' int h() { '+body+' } }\nint g() { return '+g+'; }\n'+MAIN}
    r=right or use.replace('^^','^^::')
    P[n]=dict(f=f,ro={'dep.h':dep},right=[('m.cpp',use,r)],wrong={'captured':[('m.cpp',r,use)]},meta=meta)
E0='#pragma once\nnamespace mason { struct Dep { }; }\nstruct Dep { };\n'
cap('h01-handler-type','try { throw ::Dep{}; } catch (typename [: ^^Dep :] &) { return 7; } catch (...) { return 50; }',dep=E0)
cap('h02-throw-spliced','try { throw typename [: ^^Dep :]{}; } catch (::Dep &) { return 7; } catch (...) { return 50; }',dep=E0)
cap('h03-typeid-type','return typeid(typename [: ^^Dep :]) == typeid(::Dep) ? 7 : 50;',dep=E0,inc=TI)
cap('h04-layout-local','typename [: ^^Dep :] x; return reinterpret_cast<int &>(x);')
cap('h05-layout-braces','typename [: ^^Dep :] x{}; return reinterpret_cast<int &>(x);')
cap('h06-static-local','static typename [: ^^Dep :] x; return reinterpret_cast<int &>(x);')
cap('h07-namespace-variable','return reinterpret_cast<int &>(x);',inside='typename [: ^^Dep :] x;')
cap('h08-member-of-class','S s; return reinterpret_cast<int &>(s);',inside='struct S { typename [: ^^Dep :] x; };')
cap('h09-base-clause','S s; return reinterpret_cast<int &>(s);',inside='struct S : [: ^^Dep :] { };')
cap('h10-new','void *p = new typename [: ^^Dep :]; return *static_cast<int *>(p);')
cap('h11-in-template','return tv<^^Dep>();',pre='template<std::meta::info R> int tv() { typename [:R:] x{}; return reinterpret_cast<int &>(x); }\n')
cap('h12-class-template-member','S<^^Dep> s; return reinterpret_cast<int &>(s);',pre='template<std::meta::info R> struct S { typename [:R:] x; };\n')
cap('h13-handler-in-template','return tv<^^Dep>();',pre='template<std::meta::info R> int tv() { try { throw ::Dep{}; } catch (typename [:R:] &) { return 7; } catch (...) { return 50; } }\n',dep=E0)
cap('h14-dynamic-cast','V *p = new ::Dep; return dynamic_cast<typename [: ^^Dep :] *>(p) ? 7 : 50;',dep='#pragma once\nstruct V { virtual ~V() {} };\nnamespace mason { struct Dep : V { }; }\nstruct Dep : V { };\n')
cap('h15-alias-then-handler','try { throw ::Dep{}; } catch (A &) { return 7; } catch (...) { return 50; }',inside='using A = [: ^^Dep :];',dep=E0)
cap('h16-splice-expression','return [: ^^dv :];',dep='#pragma once\nnamespace mason { int dv = 50; }\nint dv = 7;\n',use='^^dv')
cap('h17-splice-call','return [: ^^df :]();',dep='#pragma once\nnamespace mason { inline int df() { return 50; } }\ninline int df() { return 7; }\n',use='^^df')
cap('h18-splice-namespace','return [: ^^dn :]::f();',dep='#pragma once\nnamespace mason { namespace dn { inline int f() { return 50; } } }\nnamespace dn { inline int f() { return 7; } }\n',use='^^dn')
cap('h19-splice-template','typename [: ^^DT :]<int> x; return reinterpret_cast<int &>(x);',dep='#pragma once\nnamespace mason { template<class T> struct DT { T a = 50; }; }\ntemplate<class T> struct DT { T a = 7; };\n',use='^^DT')
cap('h20-splice-member','::Dep d; return d.[: ^^Dep::b :];',dep='#pragma once\nstruct B { int b = 7; };\nstruct Dep : B { };\nnamespace mason { using Dep = ::Dep; }\n',use='^^Dep')
cap('h21-default-argument-splice','return da();',inside='int da(typename [: ^^Dep :] x = {}) { return reinterpret_cast<int &>(x); }')
cap('h22-lambda','auto l = [] { typename [: ^^Dep :] x; return reinterpret_cast<int &>(x); }; return l();')
cap('h23-two-reflections-swapped','return two<^^Dep>();',pre='template<std::meta::info R> int two() { static int n = R == ^^ ::Dep ? 7 : 50; return n; }\n')
cap('h24-static-address','return &id<^^Dep> == &id<^^ ::Dep> ? 7 : 50;',pre='template<std::meta::info R> int id = 0;\n')
cap('h25-static-address-function','return &cnt<^^Dep>() == &cnt<^^ ::Dep>() ? 7 : 50;',pre='template<std::meta::info R> int &cnt() { static int n; return n; }\n')
cap('h26-tag-class-address','return Tag<^^Dep>::id() == Tag<^^ ::Dep>::id() ? 7 : 50;',pre='template<std::meta::info R> struct Tag { static int *id() { static int n; return &n; } };\n')
cap('h27-typeid-tag','return typeid(Tag<^^Dep>) == typeid(Tag<^^ ::Dep>) ? 7 : 50;',pre='template<std::meta::info R> struct Tag { };\n',inc=TI)
cap('h28-handler-tag','try { throw Tag<^^ ::Dep>{}; } catch (Tag<^^Dep> &) { return 7; } catch (...) { return 50; }',pre='template<std::meta::info R> struct Tag { };\n')
# harmless side. 'right' is the same edit Slip makes
def ok(n,f,ro={},**k): P[n]=dict(f=f,ro=ro,**k)
for u in('Dep','df','dv','denu','dn','DT'):
    dcl={'Dep':'struct Dep { };','df':'inline int df() { return 7; }','dv':'inline int dv = 7;','denu':'enum { denu = 7 };','dn':'namespace dn { }','DT':'template<class T> struct DT { };'}[u]
    ok(f'p1-right-image-as-source-{u}',{'m.cpp':'#include "dep.h"\n'+INFO+'template<std::meta::info R> struct Tag { int go() { return 7; } };\nnamespace @N@ { int h() { return Tag<^^::%s>().go(); } }\nint g() { return @N@::h(); }\n'%u+MAIN},{'dep.h':'#pragma once\nnamespace mason { %s }\n%s\n'%(dcl,dcl)})
    ok(f'p2-no-competitor-{u}',{'m.cpp':'#include "dep.h"\n'+INFO+'template<std::meta::info R> struct Tag { int go() { return 7; } };\nnamespace @N@ { int h() { return Tag<^^%s>().go(); } }\nint g() { return @N@::h(); }\n'%u+MAIN},{'dep.h':'#pragma once\n%s\n'%dcl})
    ok(f'p3-operand-moves-{u}',{'m.cpp':INFO+'template<std::meta::info R> struct Tag { int go() { return 7; } };\nnamespace @N@ { %s }\nint g() { return Tag<^^@N@::%s>().go(); }\n'%(dcl,u)+MAIN})
ok('p4-unedited-reflection-file',{'a.cpp':'namespace @N@ { int f() { return 7; } }\nint x() { return @N@::f(); }\n','m.cpp':INFO+GEN+'struct K { int k() const { return 7; } };\nint g() { return Gen<^^K>().go(); }\n'+MAIN})
ok('p5-control-global-qualified',{'m.cpp':'#include "dep.h"\nnamespace @N@ { int h() { return ::Dep().k(); } }\nint g() { return @N@::h(); }\n'+MAIN},{'dep.h':'#pragma once\nnamespace mason { struct Dep { int k() const { return 50; } }; }\nstruct Dep { int k() const { return 7; } };\n'})
C='std::meta::access_context::unchecked()'
ok('p6-meta-generator',{'m.cpp':'#include <meta>\ntemplate<std::meta::info R> struct Gen { static constexpr int n = std::meta::nonstatic_data_members_of(R, '+C+').size(); int go() { return n; } };\nnamespace @N@ { struct T { int a, b, c; }; }\nint g() { return Gen<^^@N@::T>().go(); }\n'+MAIN},meta=True)
ok('p7-meta-members-of-parent-same-result',{'m.cpp':'#include <meta>\nconsteval int cnt(std::meta::info ns) { int n = 0; for (auto m : std::meta::members_of(ns, '+C+')) n += std::meta::is_type(m); return n; }\nnamespace @N@ { struct T {}; }\nint g() { constexpr int n = cnt(std::meta::parent_of(^^@N@::T)); return n; }\n'+MAIN},meta=True)
ok('p8-meta-identifier',{'m.cpp':'#include <meta>\nnamespace @N@ { struct T {}; }\nint g() { constexpr auto s = std::meta::identifier_of(^^@N@::T); return s.size(); }\n'+MAIN},meta=True)
ok('p9-meta-display-name',{'m.cpp':'#include <meta>\nnamespace @N@ { struct T {}; }\nint g() { return std::meta::display_string_of(^^@N@::T).size(); }\n'+MAIN},meta=True)
