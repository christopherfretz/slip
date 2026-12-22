struct S { int k; S(int x = 1) : k(x) { } S(const S&) : k(2) { } S(S&&) : k(3) { } S& operator=(const S&) { k = 4; return *this; } S& operator=(S&&) { k = 5; return *this; } ~S() { } };
template<class T> T&& mv(T& t) { return static_cast<T&&>(t); }
int all_defaulted() { struct L { S s; L() = default; L(const L&) = default; L(L&&) = default; L& operator=(const L&) = default; L& operator=(L&&) = default; ~L() = default; }; L a, b(a), c(mv(a)); a = b; b = mv(c); return b.s.k; }
int all_implicit() { struct L { S s; }; L a, b(a), c(mv(a)); a = b; b = mv(c); return b.s.k; }
int closure() { S s; auto f = [s, q = S(3)](int d = S(4).k) mutable { s.k++; return s.k + q.k + d; }; auto g = f; auto h = mv(g); int (*fp)(int) = [](int i) { return i; }; return f() + g() + h() + fp(1); }
int glambda() { auto f = [](auto x, int e = S(8).k) { struct L { S s; int v = S(9).k; L() = default; }; L l; return l.s.k + x + l.v + e; }; return f(1) + f(2L); }
template<class T> int in_template() { struct L { T t; S s; int v = S(6).k; L() = default; L(const L&) = default; int m(int e = S(7).k) { return e; } }; L l; L c(l); return c.s.k + c.v + c.m(); }
int use_t() { return in_template<int>() + in_template<long>(); }
int member_init() { struct L { int v = S(5).k; static int f(int d = S(7).k) { return d; } enum E { A = sizeof(S), B = A + 1 }; }; L l; return l.v + L::f() + L::B; }
int local_union() { union U { int a; S s; U() : a(1) { } U(int) : s(3) { } ~U() { } }; U u; union V { int a = 7; long b; }; V v; union { int x; float y; }; x = 3; return u.a + v.a + x; }
constexpr int cx() { struct L { static constexpr int s(int i) { return i + 1; } int v; constexpr L() : v(s(2)) { } }; L l; return l.v; }
static_assert(cx() == 3);
int discarded() { struct L { S s; L() = default; }; struct K { S s; }; if constexpr (sizeof(int) == 1) { L l; K k; return l.s.k + k.s.k; } return 0; }
template<class T> int discarded_t() { struct L { S s; L() = default; }; if constexpr (sizeof(T) == 1) { L l; return l.s.k; } return 0; }
int use_d() { return discarded_t<int>() + discarded_t<char>(); }
int block_fn() { int later(int = 3); extern int gv; return later() + gv; }
int later(int x) { return x; } int gv = 3;
int nested() { struct A { int f() { struct B { S s; B() = default; int g() { return s.k; } }; B b; return b.g(); } }; return A{}.f(); }
struct O { S s; O(); int v = S(3).k; static int st; int w = [] { struct L { S s; L() = default; }; L l; return l.s.k; }(); };
O::O() = default;
int O::st = [] { struct L { S s; L() = default; }; L l; return l.s.k; }();
int use_o() { O o; return o.v; }
template<class T> struct CT { T t; S s; CT() = default; CT(const CT&) = default; int v = S(3).k; static inline int st = S(4).k; int unused() { return 1; } friend int fr(CT c) { return c.v; } };
int use_ct() { CT<int> c, d(c); return fr(d) + CT<int>::st; }
int defarg(int v = [] { struct L { S s; L() = default; }; L l; return l.s.k; }()) { return v; }
int use_defarg() { return defarg(); }
struct Base { S s; Base(int x) : s(x) { } }; int inh() { struct L : Base { using Base::Base; }; L l(3); return l.s.k; }
int bind() { struct P { int a; S b; }; auto [x, y] = P{1, 2}; return x + y.k; }
int stat() { static S s(3); static int n = [] { return 4; }(); int q[2] = {1, 2}; for (int i : q) n += i; return s.k + n; }
template<class T> inline int vt = S(sizeof(T)).k; int use_vt() { return vt<int>; }
struct Virt { virtual ~Virt() = default; virtual int f() { return 1; } }; int virt() { struct L : Virt { S s; ~L() = default; int f() override { return s.k; } }; L l; Virt& v = l; return v.f(); }
int noexc() { try { throw S(1); } catch (S& s) { return s.k; } }
template<class T> struct Part { int f() { return 1; } }; template<class T> struct Part<T*> { int f() { return 2; } }; template<> struct Part<int> { int f() { return 3; } }; template struct Part<long>;
int use_p() { return Part<int*>{}.f() + Part<int>{}.f(); }
int asg() { struct L { S s[2]; L() = default; }; struct K : L { K() = default; }; K k; return k.s[1].k; }
