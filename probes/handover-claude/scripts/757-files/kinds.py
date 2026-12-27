# kinds.py <regex> <tag=bin,..> [modes] [stds]: `has` stays (its body uses a read-only macro that writes `Thing`); its text names a mover in each written form
import sys,os,re
from run import *
DEP='''#pragma once
#include <type_traits>
namespace legacy { struct Thing { int n = 1; }; }
#define THING() Thing
#define RO_NAME(T) detail::Info<T>::value
#define RO_TYPE() detail::Plain
%s'''
H='''#pragma once
#include "dep.h"
#define OWN_NAME(T) detail::Info<T>::value
#define ID(...) __VA_ARGS__
#define PASTE(a, b) a##b
namespace legacy {
struct Meta { int n = 1; };
namespace md {
namespace detail {
struct Plain { int p = 5; static const int value = 5; };
template <class V> struct Info { static const int value = 4; using type = int; template <class U> struct in { static const int value = 6; }; static int fn() { return 3; } };
template <class V> struct Base { int b = 7; };
template <class V> using Alias = Info<V>;
template <class V> constexpr int var = 8;
constexpr int plainvar = 9;
enum Kind { KOne = 11 };
enum class Sc { A = 12 };
inline int fun(int x) { return x + 13; }
template <class V> int tfun(V) { return 14; }
template <class V> int xfun() { return 15; }
%s
}
%s
inline int apart() { return 8; }
}
}
'''
def f(body,extra='',ret='int',main='legacy::md::has<int>(3)',tp='class X',dx='',ddep=''):
    text='template <%s>\ninline %s has(int m) {\n  %s\n}'%(tp,ret,body)
    return ({'h.h':H%(dx,extra+text),'m.cpp':'#include "h.h"\nint main() { return %s + legacy::md::apart(); }\n'%main},{'dep.h':DEP%ddep})
R='return THING()().n + m + '
K={
 'type':f('detail::Plain q; '+R+'q.p;'),
 'member':f(R+'detail::Plain::value;'),
 'dep-member':f(R+'detail::Info<X>::value;'),
 'dep-type':f('typename detail::Info<X>::type q = 2; '+R+'q;'),
 'dep-templ':f(R+'detail::Info<X>::template in<int>::value;'),
 'dep-static':f(R+'detail::Info<X>::fn();'),
 'dep-id':f('detail::Info<X> q; '+R+'sizeof(q);'),
 'nondep-id':f(R+'detail::Info<int>::value;'),
 'alias':f(R+'detail::Alias<X>::value;'),
 'rooted':f(R+'::legacy::md::detail::Info<X>::value;'),
 'fromroot':f(R+'legacy::md::detail::Info<X>::value;'),
 'ret':f(R+'0;',ret='std::enable_if_t<detail::Info<X>::value == 4, int>'),
 'tparam':f(R+'0;',tp='class X, int N = detail::Info<X>::value'),
 'var':f(R+'detail::var<X>;'),
 'plainvar':f(R+'detail::plainvar;'),
 'enum':f(R+'detail::KOne;'),
 'scoped':f(R+'(int)detail::Sc::A;'),
 'call':f(R+'detail::fun(m);'),
 'dep-call':f(R+'detail::tfun(X(m));'),
 'explicit-call':f(R+'detail::xfun<X>();'),
 'using':f('using detail::Info; '+R+'Info<X>::value;'),
 'directive':f('using namespace detail; '+R+'Info<X>::value;'),
 'nsalias':f('namespace d = detail; '+R+'d::Info<X>::value;'),
 'own-body':f(R+'OWN_NAME(X);'),
 'arg':f(R+'ID(detail::Info<X>::value);'),
 'paste':f(R+'detail::PASTE(In, fo)<X>::value;'),
 'ro-body':f(R+'RO_NAME(X);'),
 'ro-type':f('RO_TYPE() q; '+R+'q.p;'),
 'base':f(R+'0;',extra='template <class X> struct St : detail::Base<X> { int g() { return THING()().n + this->b; } };\n',main='legacy::md::has<int>(3) + legacy::md::St<int>().g()'),
}
# the destination has the name already
TW='namespace acme { namespace md { namespace detail { %s } } }\n'
K['tw-dep-member']=f(R+'detail::Info<X>::value;',ddep=TW%'template <class V> struct Info { static const int value = 40; };')
K['tw-call']=f(R+'detail::fun(m);',ddep=TW%'inline int fun(long x) { return x + 50; }')
K['tw-call-better']=f(R+"detail::fun('a');",ddep=TW%'inline int fun(char x) { return 50; }')
K['tw-dep-call']=f(R+'detail::tfun(X(m));',ddep=TW%'inline int tfun(int) { return 50; }')
K['tw-dep-call-later']=f(R+'detail::tfun(X(m));',ddep=TW%'template <class V> int tfun(V *) { return 50; }',main='legacy::md::has<int *>(0)').__class__((f(R+'detail::tfun((X)0);',ddep=TW%'template <class V> int tfun(V *) { return 50; }',main='legacy::md::has<int *>(0)')))
K['tw-explicit']=f(R+'detail::xfun<X>();',ddep=TW%'template <class V, class W = int> int xfun() { return 50; }')
K['tw-spec']=f(R+'detail::Info<X>::value;',ddep=TW%'template <class V> struct Info; template <> struct Info<char> { static const int value = 40; };')
K['tw-fwd']=f(R+'detail::Info<X>::value;',ddep=TW%'template <class V> struct Info;')
K['tw-inline']=f(R+'detail::Info<X>::value;',ddep=TW%'inline namespace v1 { template <class V> struct Info { static const int value = 40; }; }')
if __name__=='__main__':
    B=[b.split('=') for b in sys.argv[2].split(',')]; ms=sys.argv[3].split(',') if len(sys.argv)>3 else ['engine']; st=tuple(sys.argv[4].split(',')) if len(sys.argv)>4 else ('c++20',)
    import run as Rn
    for k in K:
        if not re.search(sys.argv[1],k): continue
        for t,b in B:
            x=t.split('+'); os.environ['X757']=x[1] if len(x)>1 else ''
            Rn.env['X757']=os.environ['X757']; Rn.BIN=b
            Rn.run('K-%s-%s'%(t.replace('+','_'),k),*K[k],stds=st,modes=ms,show=())
