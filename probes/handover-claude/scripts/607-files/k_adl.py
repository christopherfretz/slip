"""kinds 3, 4, 11, 16 (C++17) and 2, 8 (C++20): selections found by argument-dependent lookup. e::E and e::R derive from a::T and b::T; whichever of a::, b:: declares
the function before the use is chosen. Each body in several places."""
P={}
T='namespace a { struct T { }; } namespace b { struct T { }; }\n'
def ctx(n,H,A,B,body,std='c++17',ty='e::E',only=None):
    """body is a statement list returning int; it names its class type as `Y`."""
    C={'fn':'int g() { using Y = %s; %s }'%(ty,body),
     'lambda':'int g() { return [] { using Y = %s; %s }(); }'%(ty,body),
     'glambda':'int g() { return [](auto y) { using Y = decltype(y); %s }(%s{}); }'%(body,ty),
     'tmpl':'template<class Y> auto h() { %s }\nint g() { return h<%s>(); }'%(body,ty),
     'tmpl_nondep':'template<class Z> auto h() { using Y = %s; %s }\nint g() { return h<int>(); }'%(ty,body),
     'class_tmpl':'template<class Y> struct O { auto h() { %s } };\nint g() { return O<%s>{}.h(); }'%(body,ty),
     'local_method':'int g() { struct L { int h() { using Y = %s; %s } }; return L{}.h(); }'%(ty,body),
     'local_method_in_tmpl':'template<class Y> auto h0() { struct L { int h() { %s } }; return L{}.h(); }\nint g() { return h0<%s>(); }'%(body,ty),
     'dmi':'struct O { int v = [] { using Y = %s; %s }(); };\nint g() { return O{}.v; }'%(ty,body)}
    for c,u in C.items():
        if only is None or c in only: P[n+'__'+c]=(H,A,B,u+'\n',std)
S=('fn','tmpl','local_method_in_tmpl')
HE=T+'namespace e { struct E : a::T, b::T { }; }\n'
def two(t): return tuple('namespace %s { %s }\n'%(ns,t.replace('@',v)) for ns,v in (('a','7'),('b','50')))
# 16
ctx('call',HE,*two('inline int f(const e::E&) { return @; }'),'return f(Y{});')
ctx('call_unevaluated',HE,'namespace a { inline char f(const e::E&) { return 0; } }\n','namespace b { inline int f(const e::E&) { return 0; } }\n','return sizeof(f(Y{})) == 1 ? 7 : 50;',only=S)
ctx('call_noexcept',HE,'namespace a { int f(const e::E&) noexcept; }\n','namespace b { int f(const e::E&); }\n','return noexcept(f(Y{})) ? 7 : 50;',only=S)
# 3
HR=T+'namespace e { struct R : a::T, b::T { }; }\n'
ctx('range_begin',HR,*two('inline int q[1] = {@}; inline int* begin(e::R&) { return q; } inline int* end(e::R&) { return q + 1; }'),'Y r; for (int i : r) return i; return 0;',ty='e::R')
HI=T+'namespace e { struct I : a::T, b::T { int k; }; struct R { I begin() { return I{{}, {}, 0}; } I end() { return I{{}, {}, 1}; } };\n%s }\n'
ST='inline int operator*(const I&) { return 7; }',"inline bool operator!=(const I& x, const I& y) { return x.k != y.k; }","inline I& operator++(I& x) { ++x.k; return x; }"
BR='Y r; for (int i : r) return i; return 50;'
ctx('range_deref',HI%(ST[1]+ST[2]),*two('inline int operator*(const e::I&) { return @; }'),BR,ty='e::R')
ctx('range_ne',HI%(ST[0]+ST[2]),'namespace a { inline bool operator!=(const e::I& x, const e::I& y) { return x.k != y.k; } }\n','namespace b { inline bool operator!=(const e::I& x, const e::I& y) { return false; } }\n',BR,ty='e::R')
ctx('range_inc',HI%(ST[0]+ST[1]),'namespace a { inline e::I& operator++(e::I& x) { ++x.k; return x; } }\n','namespace b { inline e::I& operator++(e::I& x) { x.k = 1; return x; } }\n'.replace('x.k = 1','x.k += 2'),'Y r; int n = 0; for (int i : r) { if (++n > 1) break; } return n == 1 ? 7 : 50;'.replace('e::R','Y'),ty='e::R',only=S)
# 4
HS='namespace std { template<class T> struct tuple_size; template<unsigned long I, class T> struct tuple_element; }\n'+T+'namespace e { struct E : a::T, b::T { }; }\nnamespace std { template<> struct tuple_size<e::E> { static constexpr unsigned long value = 1; }; template<> struct tuple_element<0, e::E> { using type = int; }; }\n'
ctx('bind_get',HS,*two('template<unsigned long I> inline int get(const e::E&) { return @; }'),'auto [x] = Y{}; return x;')
HS2='namespace std { template<class T> struct tuple_size; template<unsigned long I, class T> struct tuple_element; }\nnamespace e { template<class X> struct E { int k; template<unsigned long I> int get() const { return 50; } }; }\nnamespace std { template<class X> struct tuple_element<0, e::E<X>> { using type = int; }; }\n'
TS='namespace std { template<class X> struct tuple_size<e::E<X>> { static constexpr unsigned long value = 1; }; }\n'
ctx('bind_tuple_size_seen',HS2,'',TS,'auto [x] = Y{7}; return x;',ty='e::E<int>',only=('fn','tmpl','lambda'))
HS3='namespace std { template<class T> struct tuple_size; template<unsigned long I, class T> struct tuple_element { using type = int; }; }\nnamespace e { template<class X> struct E { template<unsigned long I> int get() const { return 300; } }; }\nnamespace std { template<class X> struct tuple_size<e::E<X>> { static constexpr unsigned long value = 1; }; }\n'
TE='namespace std { template<class X> struct tuple_element<0, e::E<X>> { using type = unsigned char; }; }\n'
ctx('bind_tuple_element_seen',HS3,'',TE,'auto [x] = Y{}; return x == 300 ? 7 : 50;',ty='e::E<int>',only=('fn','tmpl','lambda'))
# 11
ctx('op_addr',HE,*two('inline int operator&(const e::E&) { return @; }'),'Y yy; return &yy;')
ctx('op_comma',HE,*two('inline int operator,(const e::E&, int) { return @; }'),'return (Y{}, 1);')
ctx('op_comma_vs_builtin',HE,'','namespace a { inline int operator,(const e::E&, int) { return 50; } }\n','return (Y{}, 7);',only=S)
ctx('op_addr_vs_builtin',HE,'','namespace a { inline Q operator&(const e::E&); }\n'.replace('inline Q operator&(const e::E&);','struct Q { int k[3]; }; inline Q operator&(const e::E&) { return {}; }'),'Y yy; return sizeof(&yy) == sizeof(void*) ? 7 : 50;',only=S)
ctx('op_arrow_star',HE,*two('inline int operator->*(const e::E&, int) { return @; }'),'return Y{}->*1;',only=S)
ctx('op_minus',HE,*two('inline int operator-(const e::E&) { return @; }'),'return -Y{};',only=S)
HP=T+'namespace e { struct E : a::T, b::T { }; struct V { int m; }; struct W { E e; V* operator->() const; }; }\nnamespace a { inline e::V va{7}; } namespace b { inline e::V vb{50}; }\n'
# -> through a function whose value depends on the call inside: members only, so by conversion to a function pointer for ()
# 2, C++20
ctx('rw_ne',HE,'namespace a { inline bool operator==(const e::E&, const e::E&) { return false; } }\n','namespace b { inline bool operator==(const e::E&, const e::E&) { return true; } }\n','return Y{} != Y{} ? 7 : 50;',std='c++20')
ctx('rw_reversed',HE,'namespace a { inline bool operator==(const e::E&, int) { return true; } }\n','namespace b { inline bool operator==(const e::E&, int) { return false; } }\n','return 1 == Y{} ? 7 : 50;',std='c++20')
ctx('rw_less',HE,'namespace a { inline int operator<=>(const e::E&, const e::E&) { return -1; } }\n','namespace b { inline int operator<=>(const e::E&, const e::E&) { return 1; } }\n','return Y{} < Y{} ? 7 : 50;',std='c++20')
ctx('rw_range_ne',HI%(ST[0]+ST[2]),'namespace a { inline bool operator==(const e::I& x, const e::I& y) { return x.k == y.k; } }\n','namespace b { inline bool operator==(const e::I& x, const e::I& y) { return true; } }\n',BR,ty='e::R',std='c++20')
# 8, C++20
CO='''namespace std { using size_t = decltype(sizeof 0); template<class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template<class P = void> struct coroutine_handle; template<> struct coroutine_handle<void> { void* p; static coroutine_handle from_address(void* q) { return {q}; } void* address() const { return p; } };
template<class P> struct coroutine_handle { void* p; static coroutine_handle from_address(void* q) { return {q}; } static coroutine_handle from_promise(P& r) { return {__builtin_coro_promise(&r, alignof(P), true)}; } void* address() const { return p; } operator coroutine_handle<>() const { return {p}; } };
struct suspend_never { bool await_ready() noexcept { return true; } void await_suspend(coroutine_handle<>) noexcept { } void await_resume() noexcept { } }; }
'''
RT='inline int res; struct Q { struct promise_type { Q get_return_object() { return {}; } std::suspend_never initial_suspend() noexcept { return {}; } std::suspend_never final_suspend() noexcept { return {}; } void unhandled_exception() { } void return_void() { } }; };\ntemplate<int N> struct Aw { bool await_ready() { return true; } void await_suspend(std::coroutine_handle<>) { } int await_resume() { return N; } };\n'
COA=(CO+RT+HE,*two('inline Aw<@> operator co_await(const e::E&) { return {}; }'))
P['co_await__fn']=(*COA,'inline Q co() { res = co_await e::E{}; }\nint g() { co(); return res; }\n')
P['co_await__lambda']=(*COA,'int g() { [] () -> Q { res = co_await e::E{}; }(); return res; }\n')
P['co_await__local_method']=(*COA,'int g() { struct L { Q c() { res = co_await e::E{}; } }; L{}.c(); return res; }\n')
Q50=RT.replace('struct Q { struct promise_type','template<int N> struct PT').replace('Q get_return_object','struct Q get_return_object')
RT2='inline int res; struct Q { };\ntemplate<int N> struct PT { Q get_return_object() { res = N; return {}; } std::suspend_never initial_suspend() noexcept { return {}; } std::suspend_never final_suspend() noexcept { return {}; } void unhandled_exception() { } void return_void() { } };\nnamespace std { template<class X> struct coroutine_traits<Q, X> { using promise_type = PT<7>; }; }\nnamespace e { template<class X> struct E { }; }\n'
CT='namespace std { template<class X> struct coroutine_traits<Q, e::E<X>> { using promise_type = PT<50>; }; }\n'
P['co_traits_seen__fn']=(CO+RT2,'',CT,'inline Q c(e::E<int>) { co_return; }\nint g() { c({}); return res; }\n')
