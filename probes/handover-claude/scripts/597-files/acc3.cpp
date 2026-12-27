namespace std { template<class T> struct initializer_list { const T* b; decltype(sizeof 0) n; const T* begin() const; const T* end() const; }; }
struct T2 { int a; const int& b; }; struct S { int m; void nc(); void ex(this S& self); S* operator&() const; }; 
bool operator==(const T2&, int); T2 mk(); int f(int); int fr(const int&); int g; struct V { V(int&); V(const char*); };
struct R { int* begin(); int* end(); }; template<class T> T&& mv(T&); template<class... A> void fwd(A&&...);
void x(int i, S s, T2 t, int* p, int S::*pm, S* sp, R r) {
  (void)sizeof(i + 1); (void)noexcept(f(i)); (void)sizeof(mk().a); (void)sizeof(s.m); (void)alignof(decltype(f(i)));
  decltype(f(i)) d; (void)sizeof(sizeof(i)); int vla[sizeof(i)]; static_assert(noexcept(i)); 
  bool q = requires { f(i); s.nc(); };
  T2 a{i, i}; int& r1{i}; const int& r2 = f(i); V v1(i); V v2 = i; int&& r3 = static_cast<int&&>(i); int& r4 = (int&)i; const double& cd = i;
  *p = 1; p->~decltype(i)(); sp->m = 2; (*sp).nc(); s.*pm = 1; s.ex(); &s; __builtin_addressof(i);
  t != 1; 1 == t; mv(i); fwd(i, s.m, 1); fwd<const int&>(i);
  for (auto& e : r) e = 1; for (int e : {i, g}) {} 
  new int(i); throw s;
}
S rs(S s) { return s; } int&& rx(int&& i) { return static_cast<int&&>(i); } const int& rc(int& i) { return i; }
int ter(int i, bool b) { (b ? i : g)++; int& z = b ? i : g; (i, g) = 1; int h = (b ? i : g); return b ? i : 1; }
void in(const volatile int& i, volatile S& s) { i; s; (void)s.m; s.m; int k = i; }
int def(int i = g); int ud = def(); struct DM { int m = g; int& n = g; }; DM dm{};
template<class U> struct TT { U u; int k; void m() { k = 1; u = 2; f(k); f(this->k); this->u; k++; &k; auto l = [this] { return k; }; } };
using D = decltype((g)); template<int N> struct Nt {}; Nt<sizeof(g)> nt; int arr[2]; int ai = 0[arr]; int* ap = arr + g;
struct Copy { Copy(const Copy&); Copy(Copy&&); Copy(); }; void tc(Copy); void uc(Copy c) { tc(c); tc(Copy()); tc(static_cast<Copy&&>(c)); }
