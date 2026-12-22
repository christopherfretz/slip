namespace n { struct O { int a; O(int); O(int, int); O(const O&); }; template<class T> struct V { V(T); V(T, T); }; using I = int; struct P { O o; int b; }; }
struct A { int x; union { int u; float f; }; struct { int s, t; }; };
struct H { n::O a{1}; n::O b = {1, 2}, c = 3; static inline n::O d{4}; n::O e[2] = {{1}, 2}; int k{5}; H() : a(7), b{8, 9}, c{1} {} H(int) try : a(1) { } catch (...) { } };
n::O mk(int i) { if (i) return {1, 2}; if (i > 2) return {3}; return n::O{4}; }
void f(A a, n::O* p, const n::O& r) {
  new n::O{1}; new const n::O{1, 2}; new n::V<int>(1, 2); new (n::O)(3); new n::O[2]{{1}, {2, 3}}; new n::I{4}; new n::I(5); new n::P{{1, 2}, 3}; new auto(6);
  n::O{1}; n::O{1, 2}; n::O(1, 2); n::I{7}; n::I(8); n::V<int>{1}; n::V<int>(1, 2); n::P{1, 2}; n::P{{1}, 2}; n::V{1, 2}; n::V(3);
  throw n::O{1, 2};
  a.u; a.s; r.a; p->a;
  if (n::O x{1}; x.a) ; while (n::I y{1}) ; for (n::O z{1, 2}; ;) ;
  n::O one(1), two{1, 2}, three = {3}, four = 4, five = n::O(5); n::V<int> six(6); const n::O seven{7}; static n::O eight(8, 9);
  auto nine = n::O{9}; auto ten{10}; n::O el[] = {1, {2, 3}, n::O(4)}; A b = {1, {2}, {3, 4}}; A c = {.x = 1, .u = 2, .s = 3}; n::P q = {.o = {1, 2}, .b = 3};
  static_cast<n::O>(1); (n::O)2; (n::O){3}; n::O((1)); n::O({1, 2}); int(); (void)n::O(r);
}
void* operator new(decltype(sizeof 0), void*); struct U0 { operator n::O() const; }; void casts(U0 u, n::O o) { static_cast<n::O>(u); (n::O)o; static_cast<n::O>(o); (void)n::O(u); (A){1}; (int){2}; (int[]){3, 4}; new n::O(o); new (&o) n::O(1, 2); n::O (w)(5); static_cast<n::O&&>(o); (n::V<int>)3; }
