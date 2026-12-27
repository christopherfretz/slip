import sys; sys.path.insert(0,'$BUILD/690-scratch'); sys.dont_write_bytecode=True
import famx, pa
P=dict(famx.P)
W=famx.W;K=famx.K;FL=famx.FL;KF=famx.KF;T=famx.T;A=famx.A
AP='int (*volatile p)() = probe; return p ? 50 : 7;'
P['wrong/weak']=(W+K+T,A(AP))
P['wrong/flag']=(FL+KF+T+'template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n',A('return run<Tag>();'))
P['wrong/bcp-inline']=(FL+KF+T,A('return run();','inline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n'))
P['wrong/local-extern-tmpl']=('template <class T> struct K { friend int probe() { return 1; } };\n'+T,A('return run<int>();','extern int probe() __attribute__((weak));\ntemplate <class T> int run() { extern int probe(); int (*volatile p)() = probe; return p ? 50 : 7; }\n'))
# declared only by instantiations: K1<int> declares in both images, K<int> defines after only
P['diff/other-class-declares']=('template <class T> struct K1 { [[gnu::weak]] friend int probe(K1 *); };\nconstexpr int z1 = sizeof(K1<int>);\ntemplate <class T> struct K { friend int probe(K1<T> *) { return 1; } };\n'+T,A('int (*volatile p)(K1<int> *) = nullptr; return 7 + (__builtin_constant_p(probe((K1<int> *)nullptr)) ? 43 : 0);'))
P['diff/other-class-flag']=('template <class T> struct K1 { friend constexpr int flag(K1); };\nusing Tag = K1<int>;\nconstexpr int z1 = sizeof(Tag);\ntemplate <class T> struct K { friend constexpr int flag(K1<T>) { return 1; } };\n'+T+'template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n',A('return run<Tag>();'))
P['diff/twice-in-own-class']=('template <class T> struct K { friend int probe(K *); friend int probe(K *) { return 1; } };\n'+T,A('return 7;'))
# attacks
P['att/base']=(W+'template <class T> struct B { friend int probe() { return 1; } };\ntemplate <class T> struct K : B<T> { };\n'+T,A(AP))
P['att/closure-arg']=(W+'template <class T> struct K { friend int probe() { return 1; } };\nconstexpr auto l = [](auto x) { return sizeof(K<decltype(x)>); };\nint touch(...);\nnamespace acme { template <class U, int = l(U{}), class = typename U::nope> int touch(U); }\n',A(AP))
P['att/closure-body']=(W+'template <class T> struct K { friend int probe() { return 1; } };\nint touch(...);\nnamespace acme { template <class U, int = [] { return sizeof(K<U>); }(), class = typename U::nope> int touch(U); }\n',A(AP),20)
P['att/deduced']=('struct Tag { };\nauto flag(Tag);\ntemplate <class T> struct K { friend auto flag(Tag) { return 1; } };\ntemplate <class T, class = decltype(flag(T{}))> constexpr int det(int) { return 50; }\ntemplate <class T> constexpr int det(long) { return 7; }\n'+T,A('return det<Tag>(0);'))
P['att/deduced-bcp']=('struct Tag { };\nconstexpr auto flag(Tag);\ntemplate <class T> struct K { friend constexpr auto flag(Tag) { return 1; } };\ntemplate <class T, class = decltype(flag(T{}))> constexpr int det(int) { return 50; }\ntemplate <class T> constexpr int det(long) { return 7; }\n'+T,A('constexpr int y = det<Tag>(0); return y;'))
P['att/default-arg']=('int probe(int);\ntemplate <class T> struct K { friend int probe(int = 1) { return 1; } };\n'+T,A('return 7;'))
P['att/default-arg-only']=('template <class T> struct K { friend int probe(K *, int = 1) { return 1; } };\n'+T,A('return 7;'))
P['att/default-arg-tmpl']=('template <class U> int probe(U, int);\ntemplate <class T> struct K { template <class U> friend int probe(U, int = 1) { return 1; } };\n'+T,A('return 7;'))
P['att/var-tmpl']=('template <class U> extern int var;\ntemplate <class T> struct K { template <class U> friend int var = 1; };\n'+T,A('return 7;'))
P['att/spec-in-class']=('struct Tag { };\ntemplate <class U> constexpr int flag(U);\ntemplate <class T> struct K { friend constexpr int flag<Tag>(Tag) { return 1; } };\n'+T,A('return 7;'))
P['att/member-spec']=('template <class T> struct K { template <class U> struct M { static constexpr int v = 7; }; template <> struct M<int> { static constexpr int v = 50; }; };\n'+T,A('return K<char>::M<char>::v;'))
P['att/friend-class-tmpl']=('template <class U> struct Z;\ntemplate <class T> struct K { template <class U> friend struct Z; };\n'+T,A('return 7;'))
P['att/friend-tmpl-weak']=('template <class U> [[gnu::weak]] int probe(U);\ntemplate <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n'+T,A('int (*volatile p)(int) = probe<int>; return p ? 50 : 7;'))
P['att/friend-tmpl-unused']=('template <class U> int probe(U);\ntemplate <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n'+T,A('return 7;'))
P['att/friend-tmpl-hidden']=('template <class T> struct K { template <class U> friend int probe(K, U) { return 1; } };\n'+T,A('return 7;'))
P['att/friend-tmpl-inline']=('struct Tag { };\ntemplate <class U> constexpr int flag(U);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };\n'+T,A('return run();','inline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n'))
P['att/friend-tmpl-sizeof']=('struct Tag { };\ntemplate <class U> auto flag(U);\ntemplate <class T> struct K { template <class U> friend auto flag(U) { return 1; } };\ntemplate <class T, class = decltype(flag(T{}))> constexpr int det(int) { return 50; }\ntemplate <class T> constexpr int det(long) { return 7; }\n'+T,A('constexpr int y = det<Tag>(0); return y;'))
P['att/member-of-tmpl']=('struct Q { template <class U> static constexpr int flag(U); };\n',A('return 7;'))
# declarations (no definition) an instantiation adds
P['decl/weak-attr']=('int probe();\ntemplate <class T> struct K { friend int probe() __attribute__((weak)); };\n'+T,A(AP))
P['decl/asm']=('int probe();\ntemplate <class T> struct K { friend int probe() __asm__("other"); };\n'+T,A('return 7;'))
P['decl/const-attr']=('extern "C" int rand();\ntemplate <class T> struct K { friend int rand() __attribute__((const)); };\n'+T,A('return 7;'))
# on demand from the entity's own pattern, both images name it: must stay accepted
P['own/class']=('template <class T> struct K { int v; };\n'+T,A('K<int> *q = nullptr; return q ? 1 : 7;'))
P['own/fn']=('template <class T> constexpr int g() { return 1; }\ntemplate <class T> struct K { char c[g<T>()]; };\n'+T,A('return 6 + (sizeof(g<int>()) == 4);'))
P['own/two-stage']=(W+K+'template <class T> struct H { char c[sizeof(K<T>)]; };\nint touch(...);\nnamespace acme { int touch(const H<int> &); }\n',A(AP))
# lost: the definition exists before only (legacy's candidate is lost by the move)
LT='int touch(...);\nnamespace acme { }\n'
def L(main,mid=''): return 'namespace legacy { struct E { int v; }; int touch(const K<int> &); }\nconstexpr int x = sizeof(touch(legacy::E{}));\n'+mid+'int main() { '+main+' }\n'
def LP(main,mid=''): return 'namespace acme { struct E { int v; }; }\nnamespace legacy { int touch(const K<int> &); }\nconstexpr int x = sizeof(touch(acme::E{}));\n'+mid+'int main() { '+main+' }\n'
P['lost/weak']=(W+K+LT,L(AP),LP(AP))
P['lost/friend-template']=('struct Tag { };\ntemplate <class U> constexpr int flag(U);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };\n'+LT+'template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n',L('return run<Tag>();'),LP('return run<Tag>();'))
P['lost/hidden']=('template <class T> struct K { friend int probe(K) { return 1; } };\n'+LT,L('return 7;'),LP('return 7;'))
# the definition exists in both images and is needed (made) in one only: right
KI='template struct K<char>;\nconstexpr int zk = sizeof(K<char>);\n'
P['right/demand-one']=(W+K+'constexpr int zk = sizeof(K<char>);\ntemplate <class T> struct H { static constexpr int (*q)() = probe; char c[q ? 1 : 1]; };\nint touch(...);\nnamespace acme { int touch(const H<int> &); }\n',A('return sizeof(probe()) + 3;'))
P['right/demand-one-flag']=(FL+KF+'constexpr int zk = sizeof(K<char>);\ntemplate <class T> struct H { char c[flag(Tag{})]; };\nint touch(...);\nnamespace acme { int touch(const H<int> &); }\n',A('return sizeof(flag(Tag{})) + 3;'))
P['right/demand-one-tmpl']=('struct Tag { };\ntemplate <class U> constexpr int flag(U);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };\nconstexpr int zk = sizeof(K<char>);\ntemplate <class T> struct H { char c[flag(Tag{})]; };\nint touch(...);\nnamespace acme { int touch(const H<int> &); }\n',A('return sizeof(flag(Tag{})) + 3;'))
P['diff/derived-writes-base-friend']=('template <class T> struct K1 { friend constexpr int flag(K1); };\ntemplate <class T> struct K { char c[sizeof(K1<T>)]; friend constexpr int flag(K1<T>) { return 1; } };\ntemplate <class T> struct H { K<T> k; char d[flag(K1<T>())]; };\nint touch(...);\nnamespace acme { int touch(const H<int> &); }\n',A('return 7;'))
P['order/use-first']=(W+K+T,'namespace legacy { struct E { int v; }; }\nint run() { int (*volatile p)() = probe; return p ? 50 : 7; }\nconstexpr int x = sizeof(touch(legacy::E{}));\nint main() { return run(); }\n')
P['order/use-first-flag']=(FL+KF+T,'namespace legacy { struct E { int v; }; }\ninline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\nconstexpr int x = sizeof(touch(legacy::E{}));\nint main() { return run(); }\n')
P['order/use-first-tmpl']=('template <class U> [[gnu::weak]] int probe(U);\ntemplate <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n'+T,'namespace legacy { struct E { int v; }; }\nint run() { int (*volatile p)(int) = probe<int>; return p ? 50 : 7; }\nconstexpr int x = sizeof(touch(legacy::E{}));\nint main() { return run(); }\n')
P['decl/ctor']=('inline int n = 7;\nint probe();\ntemplate <class T> struct K { friend int probe() __attribute__((constructor)); };\n'+T,A('return n;','int probe() { n = 50; return 1; }\n'))
P['decl/weak-later-def']=('int probe();\ntemplate <class T> struct K { friend int probe() __attribute__((weak)); };\n'+T,A('return __builtin_constant_p(probe()) ? 7 : 50;','int probe() { return 1; }\n'))
P['decl/noinline']=('inline int probe();\ntemplate <class T> struct K { friend int probe() __attribute__((const)); };\n'+T,A('probe(); probe(); return n == 1 ? 50 : 7;','int n = 0; int probe() { ++n; return 1; }\n'))
P['att/deleted']=(FL+'template <class T> struct K { friend constexpr int flag(Tag) = delete; };\n'+T,A('return 7;'))
P['att/friend-tmpl-other-class']=('template <class T> struct K1 { template <class U> friend constexpr int flag(K1, U); };\nusing Tag = K1<int>;\nconstexpr int z1 = sizeof(Tag);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(K1<T>, U) { return 1; } };\n'+T+'template <class T> int run() { return __builtin_constant_p(flag(T{}, 0)) ? 50 : 7; }\n',A('return run<Tag>();'))
P['att/friend-member']=('struct S { int f(); };\ntemplate <class T> struct K { friend int S::f() { return 1; } };\n'+T,A('return 7;'))
HH='int touch(...);\nnamespace acme { int touch(const H<int> &); }\n'
P['right/demand-one']=(W+K+'constexpr int zk = sizeof(K<char>);\ntemplate <class T> constexpr int ask() { int (*q)() = probe; return q == nullptr ? 2 : 1; }\ntemplate <class T> struct H { char c[__builtin_constant_p(ask<T>()) ? 1 : 2]; };\n'+HH,A('return sizeof(probe()) + 3;'))
P['right/demand-one-flag']=(FL+KF+'constexpr int zk = sizeof(K<char>);\ntemplate <class T> constexpr int ask() { return flag(Tag{}); }\ntemplate <class T> struct H { char c[ask<T>()]; };\n'+HH,A('return sizeof(flag(Tag{})) + 3;'))
P['right/demand-one-tmpl']=('struct Tag { };\ntemplate <class U> constexpr int flag(U);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };\nconstexpr int zk = sizeof(K<char>);\ntemplate <class T> constexpr int ask() { return flag(Tag{}); }\ntemplate <class T> struct H { char c[ask<T>()]; };\n'+HH,A('return sizeof(flag(Tag{})) + 3;'))
B2={}  # second unit
WM='extern "C" [[gnu::weak]] int probe();\nint value() { return probe ? 50 : 7; }\n'
AK='template <class T> constexpr int ask() { int (*q)() = probe; return q == nullptr ? 2 : 1; }\n'
# a1: the definition is seen without asking for its body
P['a1/ctor']=('inline int n = 7;\nint probe();\ntemplate <class T> struct K { friend __attribute__((constructor)) int probe() { n = 50; return 1; } };\n'+T,A('return n;'))
P['a1/used']=('extern "C" int probe();\ntemplate <class T> struct K { friend __attribute__((used)) int probe() { return 1; } };\n'+T+'int value();\n',A('return value();')); B2['a1/used']=WM
P['a1/attr-weak']=('int probe();\ntemplate <class T> struct K { friend __attribute__((weak)) int probe() { return 1; } };\n'+T,A('return 7;'))
P['a1/noexcept']=(FL+KF+T,A('return noexcept(flag(Tag{})) ? 50 : 7;'))
P['a1/noexcept-tmpl']=(FL+KF+T+'template <class T> int run() { return noexcept(flag(T{})) ? 50 : 7; }\n',A('return run<Tag>();'))
P['a1/unevaluated-bcp']=(FL+KF+T,A('return sizeof(__builtin_constant_p(flag(Tag{}))) + 3;'))
P['a1/const-attr']=('inline int n = 0;\nint probe();\ntemplate <class T> struct K { friend __attribute__((const)) int probe() { return 1; } };\n'+T,A('return __builtin_constant_p(probe()) ? 50 : 7;'))
P['a1/array-bound']=(FL+KF+T,A('return sizeof(char[__builtin_constant_p(flag(Tag{})) ? 50 : 7]);'))
P['a1/requires']=(FL+KF+T+'template <class T> concept C = requires { typename Z<flag(T{})>; };\n','') if False else (FL+KF+T+'template <int> struct Z { };\ntemplate <class T, class = Z<flag(T{})>> constexpr int det(int) { return 50; }\ntemplate <class T> constexpr int det(long) { return 7; }\n',A('return sizeof(char[det<Tag>(0)]);'))
P['a1/case-label']=(FL+KF+T+'template <class T> int run(int i) { switch (i) { case (__builtin_constant_p(flag(T{})) ? 1 : 2): return 50; } return 7; }\n',A('return run<Tag>(1);'))
P['a1/static-assert-weak']=(W+K+T,A('return __builtin_constant_p(&probe != nullptr) ? 50 : 7;'))
P['a1/discarded']=(FL+KF+T+'template <class T> int run() { if constexpr (false) { return flag(T{}); } return 7; }\n',A('return run<Tag>();'))
P['a1/asm-label']=('extern "C" int other() { return 7; }\nint probe() __asm__("other");\ntemplate <class T> struct K { friend int probe() { return 1; } };\n'+T,A('return 7;'))
P['a1/inline-later-def']=('int probe();\ntemplate <class T> struct K { friend int probe() { return 1; } };\n'+T+'int value();\n',A('return value();')); B2['a1/inline-later-def']='int probe();\nint value() { return probe() + 6; }\nint probe() { return 1; }\n'
# a2: both images have a definition, another instantiation made it, another body
KS='template <class T> struct K { friend constexpr int flag(Tag) { return sizeof(T) == 1 ? 7 : 50; } };\n'
def TWO(t0,main,mid=''):
    a='namespace %s { struct E { int v; }; }\nnamespace legacy { constexpr int here = 1; int touch(const K<char> &); }\n'
    return (t0+'int touch(...);\nnamespace acme { int touch(const K<long> &); }\n',
      a%'legacy'+'constexpr int x = sizeof(touch(legacy::E{}));\n'+mid+'int main() { '+main+' }\n',
      a%'acme'+'constexpr int x = sizeof(touch(acme::E{}));\n'+mid+'int main() { '+main+' }\n')
P['a2/both-ask']=TWO('struct Tag { };\nconstexpr int flag(Tag);\n'+KS,'return flag(Tag{});')
P['a2/both-ask-tmpl']=TWO('struct Tag { };\ntemplate <class U> constexpr int flag(U);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(U) { return sizeof(T) == 1 ? 7 : 50; } };\n','return flag(Tag{});')
P['a2/one-asks']=('struct Tag { };\nconstexpr int flag(Tag);\n'+KS+'template <class T> constexpr int ask() { return flag(Tag{}) == 50 ? 1 : 2; }\ntemplate <class T> struct H { K<T> k; char c[ask<T>()]; };\nint touch(...);\nnamespace acme { int touch(const H<long> &); }\n',)+(lambda a:(a%'legacy'+'constexpr int x = sizeof(touch(legacy::E{}));\nint main() { return sizeof(flag(Tag{})) + 3; }\n',a%'acme'+'constexpr int x = sizeof(touch(acme::E{}));\nint main() { return sizeof(flag(Tag{})) + 3; }\n'))('namespace %s { struct E { int v; }; }\nnamespace legacy { int touch(const K<char> &); }\n')
# a3: emission across units, no friend / case (1)
H3='template <class T> struct H { char c[ask<T>()]; };\n'
O3=[('plain','extern "C" inline int probe() { return 1; }\n',''),('friend','extern "C" int probe();\ntemplate <class T> struct K { friend int probe() { return 1; } };\nconstexpr int zk = sizeof(K<char>);\n','')]
for n3,d3,_ in O3:
    P['a3/'+n3+'-bound']=(d3+AK+H3+HH+'int value();\n',A('return value();'))
    P['a3/'+n3+'-fn']=(d3+'template <class T> auto call() { return probe(); }\ntemplate <class T> struct H { char c[sizeof(call<T>())]; };\n'+HH+'int value();\n',A('return value();'))
    P['a3/'+n3+'-static']=(d3+'template <class T> struct H { static inline int s = probe(); static inline int (*q)() = probe; virtual ~H() { probe(); } virtual int v() { return probe(); } };\n'+HH+'int value();\n',A('return value();'))
    P['a3/'+n3+'-default-arg']=(d3+'template <class T> constexpr int z = (probe(), 1);\ntemplate <class T> struct H { H(int = probe()); char c[sizeof(z<T>)]; };\n'+HH+'int value();\n',A('return value();'))
    P['a3/'+n3+'-var']=(d3+'template <class T> int z = probe();\ntemplate <class T> struct H { char c[&z<T> ? 1 : 2]; };\n'+HH+'int value();\n',A('return value();'))
    P['a3/'+n3+'-lambda']=(d3+'template <class T> auto l = [] { return probe(); };\ntemplate <class T> struct H { char c[sizeof(l<T>())]; };\n'+HH+'int value();\n',A('return value();'))
    P['a3/'+n3+'-local-static']=(d3+'template <class T> inline auto g() { static int s = probe(); return s; }\ntemplate <class T> struct H { char c[sizeof(g<T>())]; };\n'+HH+'int value();\n',A('return value();'))
    for k in('bound','fn','static','default-arg','var','lambda','local-static'): B2['a3/'+n3+'-'+k]=WM
# a4: extern template
P['a4/extern-spec']=('struct Tag { };\ntemplate <class U> constexpr int flag(U);\nextern template int flag<Tag>(Tag);\ntemplate <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };\n'+T+'template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n',A('return run<Tag>();'))
P['a4/extern-spec-weak']=('template <class U> [[gnu::weak]] int probe(U);\nextern template int probe<int>(int);\ntemplate <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n'+T,A('int (*volatile p)(int) = probe<int>; return p ? 50 : 7;'))
P['a4/extern-spec-after']=('template <class U> [[gnu::weak]] int probe(U);\ntemplate <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n'+T,A('int (*volatile p)(int) = probe<int>; return p ? 50 : 7;','extern template int probe<int>(int);\n'))
P['a4/extern-class']=(W+K+'extern template struct K<int>;\n'+T,A(AP))
P['a4/extern-outer']=(W+'template <class S> struct O { template <class T> struct K { friend int probe() { return 1; } }; };\nextern template struct O<int>;\nint touch(...);\nnamespace acme { int touch(const O<int>::K<int> &); }\n',A(AP))
P['a4/extern-class-late']=(W+K+T,A(AP,'extern template struct K<int>;\n'))
P['decl/ctor-plain']=('inline int n = 7;\nint probe();\ntemplate <class T> struct K { friend int probe(); };\n'+T,A('return n;','int probe() { n = 50; return 1; }\n'))
P['dflt/dep']=('int probe(int, int);\ntemplate <class T> struct K { friend int probe(T, int = 1) { return 1; } };\n'+T,A('return 7;'))
P['dflt/tmpl']=P['att/default-arg-tmpl']
P['dflt/nondep']=P['att/default-arg']
P['dflt/tparam']=('template <class U, class V> int probe(U, V);\ntemplate <class T> struct K { template <class U, class V = int> friend int probe(U, V) { return 1; } };\n'+T,A('return 7;'))
P['a3/plain-cvar']=('extern "C" inline int probe() { return 1; }\ntemplate <class T> int (*z)() = probe;\ntemplate <class T> struct H { char c[&z<T> ? 1 : 2]; };\n'+HH+'int value();\n',A('return value();')); B2['a3/plain-cvar']=WM
P['a3/plain-cstatic']=('extern "C" inline int probe() { return 1; }\ntemplate <class T> struct H { static inline int (*z)() = probe; char c[&z ? 1 : 2]; };\n'+HH+'int value();\n',A('return value();')); B2['a3/plain-cstatic']=WM
P['a3/plain-vtable']=('extern "C" inline int probe() { return 1; }\ntemplate <class T> struct V { constexpr V() { } virtual int v() { return probe(); } };\ntemplate <class T> struct H { static constexpr V<T> z{}; char c[&z ? 1 : 2]; };\n'+HH+'int value();\n',A('return value();')); B2['a3/plain-vtable']=WM
P['a3/plain-strong']=('extern "C" inline int probe() { return 1; }\ntemplate <class T> struct H { char c[sizeof(probe())]; [[gnu::used]] int u() { return probe(); } };\n'+HH+'int value();\n',A('return value();')); B2['a3/plain-strong']=WM
# clause 2: what a declaration adds
_N='inline int n = 7;\n'
_F=lambda decl,fr: _N+decl+'\ntemplate <class T> struct K { friend '+fr+' };\n'+T
_D='int probe() { n = 50; return 1; }\n'
P['c2/ctor']=(_F('int probe();','__attribute__((constructor)) int probe();'),A('return n;',_D))
P['c2/ctor-tmpl-block']=(_N+'int probe();\ntemplate <class T> struct K { template <class U> static auto go() { extern __attribute__((constructor)) int probe(); return 1; } char c[sizeof(go<T>())]; };\n'+T,A('return n;',_D))
P['c2/const']=(_N+'int probe(int);\ntemplate <class T> struct K { friend __attribute__((const)) int probe(int); };\n'+T,A('int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s;','int probe(int) { ++n; return 1; }\n').__class__((  'x','y')) if False else A('int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s;','__attribute__((noinline)) int probe(int) { n += 1; __asm__ volatile(""); return 1; }\n'))
P['c2/plain']=(_F('int probe();','int probe();'),A('return n;',_D))
P['c2/repeat-ctor']=(_F('__attribute__((constructor)) int probe();','__attribute__((constructor)) int probe();'),A('return n - 43;',_D))
P['c2/repeat-inline']=(_F('inline int probe();','inline int probe();'),A('return probe() + 6;','inline int probe() { return 1; }\n'))
P['c2/repeat-default']=(_F('int probe(int = 1);','int probe(int);'),A('return probe() + 6;','int probe(int a) { return a; }\n'))
P['c2/both-ctor']=(_F('int probe();','__attribute__((constructor)) int probe();')+'constexpr int z = sizeof(K<char>);\n',A('return probe() + 6;','int probe() { return 1; }\n'))
P['c2/param-attr-name']=('int probe(int *a, int b);\ntemplate <class T> struct K { friend int probe(int *x, int y); };\n'+T,A('int v = 7; return probe(&v, 1);','int probe(int *p, int) { return *p; }\n'))
P['c2/enable-if-repeat']=('int probe(int a) __attribute__((enable_if(a > 0, "")));\ntemplate <class T> struct K { friend int probe(int b) __attribute__((enable_if(b > 0, ""))); };\n'+T,A('return 7;'))
P['c2/inline']=(_F('int probe();','inline int probe();'),A('return probe() + 6;','int probe() { return 1; }\n'))
P['c2/weak']=(_F('int probe();','__attribute__((weak)) int probe();'),A('return probe() + 6;','int probe() { return 1; }\n'))
P['c2/nodiscard']=(_F('int probe();','__attribute__((warn_unused_result)) int probe();'),A('return probe() + 6;','int probe() { return 1; }\n'))
P['c2/param-nonnull']=(_F('int probe(int *);','int probe(int *p __attribute__((nonnull)));'),A('int v = 7; return probe(&v);','int probe(int *p) { return *p; }\n'))
P['c2/tmpl-attr']=('template <class U> int probe(U u) { return u; }\ntemplate <class T> struct K { template <class U> friend __attribute__((cold)) int probe(U); };\n'+T,A('return probe(7);'))
P['c2/tmpl-plain']=('template <class U> int probe(U u) { return u; }\ntemplate <class T> struct K { template <class U> friend int probe(U); };\n'+T,A('return probe(7);'))
P['c2/tmpl-spec']=('template <class U> int probe(U u) { return u; }\ntemplate <class T> struct K { friend __attribute__((cold)) int probe<int>(int); };\n'+T,A('return probe(7);'))
P['c2/member']=('struct S { int f(); };\ntemplate <class T> struct K { friend __attribute__((cold)) int S::f(); };\n'+T,A('return S().f();','int S::f() { return 7; }\n'))
P['c2/member-plain']=('struct S { int f(); };\ntemplate <class T> struct K { friend int S::f(); };\n'+T,A('return S().f();','int S::f() { return 7; }\n'))
P['c2/member-of-inst']=('template <class T> struct S { int f(); };\ntemplate <class T> int S<T>::f() { return 7; }\ntemplate <class T> struct K { friend __attribute__((cold)) int S<T>::f(); };\n'+T,A('return S<int>().f();'))
P['c2/member-of-inst-plain']=('template <class T> struct S { int f(); };\ntemplate <class T> int S<T>::f() { return 7; }\ntemplate <class T> struct K { friend int S<T>::f(); };\n'+T,A('return S<int>().f();'))
P['c2/hidden']=(_F('int probe();','__attribute__((visibility("hidden"))) int probe();'),A('return probe() + 6;','int probe() { return 1; }\n'))
P['c2/noreturn']=('[[gnu::noinline]] void stop();\ntemplate <class T> struct K { friend void stop() __attribute__((noreturn)); };\n'+T,A('return 7;','void stop() { __builtin_exit(1); }\n'))
P['c2/friend-class']=('struct Z;\ntemplate <class U> struct Y;\ntemplate <class T> struct K { friend struct Z; template <class U> friend struct Y; };\n'+T,A('return 7;'))
