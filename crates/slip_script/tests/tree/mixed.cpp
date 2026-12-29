template<class T> [[nodiscard]] inline const T* pf(T a); template<class T> static int sv = 2; template<class T> using At = T*; struct Q { template<class U> explicit Q(U); template<class U> friend void fr(U); template<class U> operator U(); };
template<class T> requires (sizeof(T) > 1) auto rq(T) -> int; template<class T> struct [[deprecated]] CT; template<class T> auto dv(T) { return 1; }
struct O { int a; O(int); O(const O&); }; int h(const O&); int h2(const O&, int); void vt(...); struct Ag { int x; int y; }; int ha(Ag); int hr(const Ag&); int hi(const int&); 
void t(O x, int i, Ag g) { h({x}); h2({x}, 1); h({O{x}}); hr({g}); ha({g}); hi({i}); O a{x}; O b = {x}; O c({x}); }
void s(int i) { [[unknown::q]] i++; [[]] i++; [[likely, unknown::z]] i--; [[unknown::w]] int k; [[unknown::l]] lab: i++; goto lab; }
template<class T> struct X { template<class U> void m(U); static int z; struct N; }; template<class T> template<class U> void X<T>::m(U u) { u; } template<class T> int X<T>::z = 1; template<class T> struct X<T>::N { int k; };
int u1 = sizeof(X<int>*); X<int>* up = (X<int>*)nullptr; auto fl = [](X<int> p) -> X<long>* { return nullptr; }; int arr[sizeof(int) + 1]; void ex(int n) { new int[n][3]; int v[n + 1]; static_cast<X<int>*>(up); }
struct BF { int k = 1, *l = &k; BF() : k(2), l{} {} BF(int) : BF() {} }; struct V : virtual BF { using BF::BF; V() : BF(3) {} };
template<class... T> struct Mix : T... { Mix(T... t) : T(t)... {} }; enum class Z : unsigned long { a }; struct Bi { int b : 3 = 1; mutable int c; };
namespace std { template<class E> struct initializer_list { const E* b; decltype(sizeof 0) n; const E* begin() const; const E* end() const; }; }
void il(std::initializer_list<int>); void m2() { il({1, 2}); for (int q : {1, 2}) ; Ag g{.x = 1, .y = {2}}; int m[2][2] = {1, 2, {3}}; auto [p1, p2] = g; if (auto [e, f] = g; e) ; }
__attribute__((unused)) static int gg, *gh; void (*sig(int a, void (*b)(int)))(int); extern "C++" { namespace w { int o; } } typedef int I, *PI; ; asm("nop"); struct { union { int u; float v; }; } an; 
void w3(int i) { if (i) L1: ; switch (i) case 1: i++; for (;;) {} do ; while (0); {} int (*pf2)(int) = nullptr, k(1), j{2}; const auto& rr = i; }
