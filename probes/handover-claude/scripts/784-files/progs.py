# name -> (header dep/shape.h, owned a.cpp, value as written, value with everything moved by hand or None = same)
H='''template <class T> struct %s { T v; constexpr %s(T t) : v(t) {} static constexpr int id = %d; };
'''
def F(n,i): return H%(n,n,i)
W='template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; };'
def own(body,main='legacy::W<1>::n'): return f'namespace legacy {{ {body} }}\nint main() {{ return {main}; }}\n'
P={}
# wrong twins: the placeholder's template changes, 7 -> 50
P['w-using']=(f'namespace lib {{ {F("F",7)} }}\nnamespace lib2 {{ {F("F",50)} }}\nnamespace legacy {{ using lib::F; }}\nnamespace acme {{ using lib2::F; }}\n',own(W),7,50)
P['w-hidden']=(F('F',7)+f'namespace legacy {{ }}\nnamespace acme {{ {F("F",50)} }}\n',own(W),7,50)
P['w-alias']=(f'namespace lib {{ {F("F",7)}{F("G",50)} }}\nnamespace legacy {{ template <class T> using F = lib::F<T>; }}\nnamespace acme {{ template <class T> using F = lib::G<T>; }}\n',own(W),7,50)
P['w-inline']=(F('F',7)+f'namespace legacy {{ }}\nnamespace acme {{ inline namespace v2 {{ {F("F",50)} }} }}\n',own(W),7,50)
Q='template <template <class> class TT> struct Q { template <TT X> struct V { V *p; static constexpr int n = decltype(X)::id; }; };'
P['w-ttp']=(f'{Q}\n'+F('F',7)+f'namespace legacy {{ }}\nnamespace acme {{ {F("F",50)} }}\n',own('using U = Q<F>; struct K { static constexpr int n = U::V<1>::n; };','legacy::K::n'),7,50)
P['w-ttp-in']=(F('F',7)+f'namespace legacy {{ }}\nnamespace acme {{ {F("F",50)} }}\n',own(Q+' struct K { static constexpr int n = Q<F>::V<1>::n; };','legacy::K::n'),7,50)
T='template <template <F> class TT> struct Q { Q *p; template <F X> struct I { I *q; static constexpr int n = TT<X>::n * 0 + decltype(X)::id; }; };'
P['w-ttp-parm']=(F('F',7)+f'namespace legacy {{ }}\nnamespace acme {{ {F("F",50)} }}\n',own('template <F X> struct C { static constexpr int n = 1; }; '+T,'legacy::Q<legacy::C>::I<1>::n'),7,50)
# the same with the name inside a read-only macro, which no edit can reach
for k in ('using','hidden','alias','inline','ttp-parm'):
    h,o,a,b=P['w-'+k]; P['w-macro-'+k]=(h+'#define PARAM F X\n',o.replace('<F X>','<PARAM>').replace('<F>','<PARAM>'),a,b)
# wrong twin at a use: the guide deduces another specialisation when S moves
P['w-guide']=('''template <class T> long probe(T);
template <class T> struct F { int v; template <class U> constexpr F(U u) : v(u.n) {} static constexpr int id = sizeof(T) == sizeof(long) ? 7 : 50; };
template <class U> F(U) -> F<decltype(probe(U{}))>;
template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; };
namespace legacy { }
namespace acme { template <class T> requires (sizeof(T) > 0) char probe(T); }
''','namespace legacy { struct S { int n = 3; }; }\nint main() { return W<legacy::S{}>::n; }\n',7,50)
P['w-guide-out']=(P['w-guide'][0].replace('''W { W *p; static constexpr int n = decltype(X)::id; };''','W { W *p; };\ntemplate <F X> constexpr int look(W<X>) { return decltype(X)::id; }'),'namespace legacy { struct S { int n = 3; }; }\nint main() { return look(W<legacy::S{}>{}); }\n',7,50)
P['r-guide-local']=('''template <class T> struct F { T v; constexpr F(T t) : v(t) {} static constexpr int id = sizeof(T) == sizeof(long) ? 7 : 50; };
F(int) -> F<long>;
template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; };
''','namespace legacy { struct S { int n = W<1>::n; }; }\nint main() { return legacy::S{}.n; }\n',7,None)
# right twins
own2=F('F',7)
P['r-both']=('',own(own2+W),7,None)
P['r-double']=('',own(own2+W,'legacy::W<1.0>::n + legacy::W<1>::n'),14,None)
P['r-only-F']=('namespace legacy { }\n',f'namespace legacy {{ {own2} }}\nusing legacy::F;\n{W}\nint main() {{ return W<1>::n; }}\n',7,None)
P['r-small']=(F('F',7)+W+'\n','namespace legacy { struct S { int n = 3; }; }\nint main() { legacy::S s; return s.n + W<1>::n; }\n',10,None)
P['r-small-unused']=(F('F',7)+W+'\n','namespace legacy { struct S { int n = 3; }; }\nint main() { legacy::S s; return s.n; }\n',3,None)
P['r-S-arg']=(F('F',7)+W+'\n','namespace legacy { struct S { int n = 3; }; }\nint main() { return W<legacy::S{}>::n; }\n',7,None)
# rows 80 and 81
P['r-row80']=('','namespace legacy { template <class T> struct H2 { static constexpr int id = 7; H2(T) {} }; template <class T> inline H2 vt2 = T{}; }\nauto *use = &legacy::vt2<int>;\nint main() { return use->id; }\n',7,None)
P['r-row80-dep']=('template <class T> struct H2 { static constexpr int id = 7; H2(T) {} };\ntemplate <class T> inline H2 vt2 = T{};\nauto *use = &vt2<int>;\n','namespace legacy { struct S { int n = 3; }; }\nint main() { legacy::S s; return s.n; }\n',3,None)
P['r-row81']=('','namespace legacy { template <class T> struct H2 { T v; H2(T t) : v(t) {} }; int pick(...) { return 3; } int pick(H2<int> *) { return 4; } template <class T> int f(T t) { return pick(new H2(t)) + pick(new H2{t}); } }\nint main() { return legacy::f(1); }\n',8,None)
P['r-row81-dep']=('int pick(...);\ntemplate <class T> struct H2 { H2(T) {} };\ntemplate <class T> void f(T t) { pick(new H2(t)); pick(new H2{t}); }\n','namespace legacy { struct S { int n = 3; }; }\nint main() { legacy::S s; return s.n; }\n',3,None)
# other places, F moves with them
def pl(name,body,main,v): P['p-'+name]=('',own(own2+body,main),v,None)
pl('variable','template <F X> constexpr int var = X.v; template <F X> struct W { W *p; static constexpr int n = var<X>; };','legacy::W<4>::n + legacy::var<3>',7)
pl('alias',W+' template <F X> using A = W<X>;','legacy::A<1>::n',7)
pl('function','template <F X> int f() { return X.v + decltype(X)::id; }','legacy::f<1>()',8)
pl('member-function','struct O { template <F X> struct R { constexpr int get() const { return X.v; } }; template <F X> static int f() { R<X> r; return r.get(); } };','legacy::O::f<5>()',5)
pl('nested','struct O { template <F X> struct I { I *p; static constexpr int n = decltype(X)::id; }; };','legacy::O::I<1>::n',7)
pl('nested-in-template','template <class T> struct O { template <F X> struct I { I *p; static constexpr int n = decltype(X)::id + sizeof(T); }; };','legacy::O<char>::I<1>::n',8)
pl('partial','template <F X, class T> struct W { W *p; static constexpr int n = 1; }; template <F X> struct W<X, int> { W *p; static constexpr int n = decltype(X)::id; };','legacy::W<1, int>::n + legacy::W<1, char>::n',8)
pl('pack','template <F... Xs> struct W { W *p; static constexpr int n = (0 + ... + decltype(Xs)::id); };','legacy::W<1, 2.0>::n',14)
pl('default','template <F X = 1> struct W { W *p; static constexpr int n = decltype(X)::id; };','legacy::W<>::n',7)
P['p-nested-name']=('',f'namespace legacy {{ namespace inner {{ {own2} }} template <inner::F X> struct W {{ W *p; static constexpr int n = decltype(X)::id; }}; }}\nint main() {{ return legacy::W<1>::n; }}\n',7,None)
P['p-nested-name-global']=('',f'namespace legacy {{ namespace inner {{ {own2} }} template <::legacy::inner::F X> struct W {{ W *p; static constexpr int n = decltype(X)::id; }}; }}\nint main() {{ return legacy::W<1>::n; }}\n',7,None)
pl('auto','template <auto X> struct W { W *p; static constexpr int n = X.v; };','legacy::W<legacy::F(4)>::n',4)
pl('decltype-auto','template <decltype(auto) X> struct W { W *p; static constexpr int n = X.v; };','legacy::W<legacy::F(4)>::n',4)
pl('conversion','template <F X> struct W { constexpr operator int() const { return X.v; } };','int(legacy::W<6>{})',6)
pl('alias-placeholder','template <class T> using B = F<T>; template <B X> struct W { W *p; static constexpr int n = decltype(X)::id; };','legacy::W<1>::n',7)
pl('ttp',Q,'legacy::Q<legacy::F>::V<1>::n',7)
pl('friend','template <F X> struct W { friend int g(W) { return decltype(X)::id; } };','g(legacy::W<1>{})',7)
pl('out-of-class','template <F X> struct W { int m(); }; template <F X> int W<X>::m() { return X.v; }','legacy::W<6>{}.m()',6)
pl('ttp-parm','template <F X> struct C { static constexpr int n = decltype(X)::id; }; template <template <F> class TT> struct Q { Q *p; static constexpr int n = TT<1>::n; };','legacy::Q<legacy::C>::n',7)

# old shapes of rows 80 and 81 with wrong twins, C++17 up
def H2(i): return 'template <class T> struct H2 { T v; H2(T t) : v(t) {} static constexpr int id = %d; };'%i
def hid(m=''): return f'{H2(7)}\n{m}namespace legacy {{ }}\nnamespace acme {{ {H2(50)} }}\n'
VB='template <class T> inline H2 vt2 = T{};'; NB='template <class T> int f(T t) { return (new H2(t))->id; }'; NC='template <class T> int f(T t) { return (new H2{t})->id; }'
P['o-var-hid']=(hid(),own(VB,'legacy::vt2<int>.id'),7,50)
P['o-new-hid']=(hid(),own(NB,'legacy::f(1)'),7,50)
P['o-newb-hid']=(hid(),own(NC,'legacy::f(1)'),7,50)
P['o-var-mac']=(hid('#define TYPE H2\n'),own(VB.replace('H2','TYPE'),'legacy::vt2<int>.id'),7,50)
P['o-new-mac']=(hid('#define TYPE H2\n'),own(NB.replace('H2','TYPE'),'legacy::f(1)'),7,50)
P['o-newb-mac']=(hid('#define TYPE H2\n'),own(NC.replace('H2','TYPE'),'legacy::f(1)'),7,50)
P['o-var']=('',own(H2(7)+' '+VB,'legacy::vt2<int>.id'),7,None)
P['o-new']=('',own(H2(7)+' '+NB,'legacy::f(1)'),7,None)
P['o-auto']=(f'template <auto X> struct W {{ W *p; static constexpr int n = X; }};\n','namespace legacy { constexpr int k = 7; }\nint main() { return W<legacy::k>::n; }\n',7,None)
# the library's constant_wrapper (libstdc++ 16.1 <utility>, C++26), reduced; every one of <utility> <any> <atomic> <latch> <semaphore> is refused for it alone
CW='''namespace lib {
template <class T> struct Fixed { using type = T; constexpr Fixed(type v) noexcept : data(v) {} type data; };
template <Fixed X, class = typename decltype(Fixed(X))::type> struct Constant;
template <class T> concept Param = requires { typename Constant<T::value>; };
struct Operators {
  template <Param L, Param R> friend constexpr auto operator+(L, R) noexcept -> Constant<(L::value + R::value)> { return {}; }
};
template <Fixed X, class> struct Constant : Operators {
  static constexpr const auto &value = X.data;
  using type = Constant;
  using value_type = typename decltype(X)::type;
};
}
'''
IC='''namespace lib {
template <class T, T v> struct Constant { static constexpr T value = v; using type = Constant; using value_type = T; };
template <class T, T l, T r> constexpr auto operator+(Constant<T, l>, Constant<T, r>) noexcept -> Constant<T, l + r> { return {}; }
}
'''
ACME='namespace acme { template <class T> requires (sizeof(T) > 0) constexpr T operator+(T, T) { return T{50}; } }\n'
OP='namespace legacy { struct S { int n; }; template <class T> constexpr T operator+(T l, T r) { return T{l.n + r.n}; } }\n'
for n,h,c in(('cw',CW,'lib::Constant<legacy::S{%d}>'),('ic',IC,'lib::Constant<legacy::S, legacy::S{%d}>')):
    u='int main() { return decltype(%s{} + %s{})::value.n; }\n'%(c%3,c%4)
    P[n+'-beside']=(h,'namespace legacy { struct S { int n = 3; }; }\nint main() { return legacy::S{}.n; }\n',3,None)
    P[n+'-right']=(h+'namespace acme { }\n',OP+u,7,None)
    P[n+'-wrong']=(h+ACME,OP+u,7,50)
