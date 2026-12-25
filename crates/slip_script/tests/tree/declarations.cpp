namespace n { int a; namespace { int an; } } namespace n::m { int b; } namespace al = n::m; using namespace n; using n::a; inline namespace il { }
extern "C" int ec(int); extern "C" { int ec2(); }
int v, *pv = &v, arr[3], (*fp)(int) = 0;
struct S; enum class E : int; enum Ea { x1, x2 = 2, x3 };
struct [[nodiscard]] B1 { }; struct B2 { }; template<class T> struct TB { };
struct D : public B1, private virtual B2, TB<int> { D(); D(int a) : B1(), m(a), n{1} { } explicit D(long) noexcept; ~D() = default; D(const D&) = delete;
 public: int m; int n = 3; int bf : 4; static int s; int f(int p, int q = 2) const; friend void ff(D&); friend struct S; virtual void pv() = 0; operator int(); struct Nest { int k; }; enum { u1 }; typedef int Td; using Al = int; using B1::B1; int o1, *o2; };
int D::s = 1; int D::f(int p, int q) const { return p; }
template<class T, int N = 3, template<class> class TT = TB> struct Tm { T t[N]; void g(); template<class U> void h(U u) { t; } };
template<class T, int N, template<class> class TT> void Tm<T, N, TT>::g() { this->t; }
template<class T> struct Tm<T*, 4> { }; template<> struct Tm<int, 1> { int e; };
template<class T> T ft(T a) { return a + 1; } template<> int ft<int>(int a) { return a; } template long ft<long>(long);
template struct Tm<int, 5>; template<class T> int vt = 1; template<class T> using At = TB<T>; int use = vt<int> + ft(3) + ft<short>(2);
template<class T> concept C = sizeof(T) > 1; template<C T> void cc(T) requires (sizeof(T) > 2); void ab(C auto x);
struct Ty { } tyv; struct { int q; } anon; typedef struct { int z; } TdS;
alignas(8) int al8; [[deprecated("x"), maybe_unused]] int two __attribute__((aligned(16)));
int ((par)); auto tr(int a) -> int; int noex() noexcept(sizeof(int) == 4); static_assert(sizeof(int) == 4);
template<class... Ts> void pk(Ts... ts) { (ts + ...); pk(ts...); sizeof...(ts); }
struct PB { template<class... A> PB(A... a) : x(a...), y{1} {} int x; int y; };
int fd(int (*cb)(int inner), int arrp[4]);
TB<TB<int>> nested; TB<decltype(v)> dd;
