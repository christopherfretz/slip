template<class A, class B> concept Same = __is_same(A, B);
template<class T> concept Big = requires(T a, int n) { a + n; { a.f() } noexcept -> Same<int>; typename T::type; requires sizeof(T) > 1; };
struct Self { int m; int get(this Self s, int i) { return s.m + i; } int use() { return get(1) + this->get(2); } explicit(sizeof(int) == 4) Self(int); Self(); int operator[](int, int); static int operator()(int); };
template<class... T> auto pick(T... t) { return t...[0]; }
template<class... T> requires (sizeof...(T) > 1) int fold(T... t) { return (t + ... + 0) + (... + t) + ((t = 0), ...); }
int gen(int i) { return _Generic(i, int: 1, default: 2) + __builtin_offsetof(Self, m) + __alignof__(int); }
enum class Hue { red, green }; int hue(Hue h) { using enum Hue; switch (h) { case red: return 1; default: return static_cast<int>(green); } }
struct Base { virtual ~Base(); virtual int v(int) const; protected: Base(int); int k; }; struct Der final : public virtual Base { using Base::Base; int v(int) const override; using Base::k; };
int Base::v(int a) const { return Base::k + a; } int Der::v(int b) const { return Base::v(b) + this->Base::k + (*this).k; }
template<class T> struct Dep { typename T::type x; int f() { return this->x + T::value + x.template g<int>(1) + T(2) + T{3, 4} + f(); } static constexpr int c = T::value; };
int um(int Self::* pm, Self s, Self* p, int (Self::*pf)()) { s.*pm = 1; p->*pm; (s.*pf)(); (p->*pf)(); s[1, 2]; s(3); &Self::m; &Self::use; return s.*pm; }
void go(int i) { static int once = gen(1); extern int out; int loc(int); struct L { int a; int f() { return a; } } l; l.f(); if consteval { i; } else { ++i; } if (int j = i; j) { } void* t = &&end; goto *t; end: ; }
int operator""_km(unsigned long long); int km = 12_km; auto s8 = u8"x"; long long big = 1'000'000LL;
int def(int a, int b = gen(3), int c = 4); int def(int a, int b, int c) { return a; } int use_def = def(1) + def(1, 2);
void vla(int n) { int a[n]; sizeof a; __typeof__(n) q = n; __extension__ n; __real__ 1.0; }
template<int N, class T = int, T V = N> struct Nt { static int f(); }; int nt = Nt<1 + 2, int, 3>::f() + Nt<4>::f();
template<class T> int over(T); template<> int over<long>(long); int ov = over<int>(1) + (over<char>)('c');
constexpr int ce = [](auto... x) { return sizeof...(x); }(1, 2); auto rec = [n = 1, &p = ce]() mutable { return n++; };
template<class T> void un(T a) { T{a}; T({a, 1}); T(a, 2); T(); T{}; new T{a, 1}; new T(a); T b{a}; T c(a, 1); T d = {a}; auto e{a}; }
