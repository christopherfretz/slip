// std: c++26
// Comprehensive written-tree audit covering W1-W10, SF3-SF6, R1/R3/R4/R5, and
// variant probes across implicit Kiln nodes and template-pattern reads.

namespace N {
struct T {
  int a;
  int b;
};
enum class Col { cr, cg };
}  // namespace N

// SF5: forward declarations are other_declaration, not definitions.
struct Fwd;
enum class E2 : int;
template <class T>
struct FwdT;

// SF4: non-entity declarations (`using enum`, `using namespace`, `static_assert`).
using enum N::Col;
using namespace N;
static_assert(sizeof(int) > 0, "ok");

// R1: return type qualifier before declarator, and mem-inits out of decl order.
N::T out_of_order(int k) { return N::T{k, k + 1}; }
struct MemOrder {
  int a;
  int b;
  MemOrder() : b(2), a(1) {}
};

// W1: condition variables in if / while / switch / for (with and without init).
int probe_cond(int);
void w1_cond_vars(int k) {
  if (int x = probe_cond(k)) {
    (void)x;
  }
  if (int init = k; int y = probe_cond(init)) {
    (void)y;
  }
  while (int w = probe_cond(k)) {
    (void)w;
    break;
  }
  switch (int s = probe_cond(k)) {
    default:
      (void)s;
  }
  for (; int f = probe_cond(k);) {
    (void)f;
    break;
  }
}

// W2: GNU binary conditional `a ?: b` (and nested `a ?: b ?: c`).
struct Pair2 {
  int a;
  int b;
  int c;
};
int w2_elvis(Pair2 s) {
  int q = s.a ?: s.b;
  int r = s.a ?: s.b ?: s.c;
  return q + r;
}

// W3: user `operator->` and chained `operator->`.
struct Leaf {
  int v;
};
struct MidPtr {
  Leaf* p;
  Leaf* operator->() const { return p; }
};
struct TopPtr {
  MidPtr m;
  MidPtr operator->() const { return m; }
};
int w3_arrow(MidPtr mp, TopPtr tp, Leaf* raw) {
  return mp->v + tp->v + raw->v;
}

// W4 & R3: brace elision, empty braces, and designated initializers.
struct Inner {
  int u;
  int v;
};
struct Outer {
  int a;
  Inner in;
  int b;
};
Outer w4_s4{1};
Outer w4_s5 = {1};
Outer w4_s2{.a = 1};
Outer w4_s3{1, 2, 3};
Outer w4_s6{.in.u = 7};
Outer w4_s7{.in.u = 7, .in.v = 8};
Outer w4_s0{};

// W5: generic lambda, constrained generic lambda, and abbreviated auto lambda.
template <class T>
concept Pos = sizeof(T) > 0;
void w5_lambdas() {
  auto l1 = []<class T>(T t) { return t; };
  auto l2 = []<class T>
    requires Pos<T>
  (T t)
    requires(sizeof(T) > 0)
  { return t; };
  auto l3 = [](auto x) { return x; };
  (void)l1(1);
  (void)l2(2);
  (void)l3(3);
}

// W6: constructor mem-initializers of a template (paren, braced, and base).
struct M2 {
  M2(int, int);
};
template <class T>
struct BaseT {
  T bv;
  BaseT(T x) : bv(x) {}
};
template <class T>
struct DerivedT : BaseT<T> {
  T a;
  M2 m;
  DerivedT(T x) : BaseT<T>(x), a{x + 1}, m(x, 2) {}
};

// W7: template-head requires, trailing requires, constrained param, requires-expr params.
template <class T>
  requires Pos<T>
T w7_twice(T t) {
  return t + t;
}
template <class T>
T w7_thrice(T t)
  requires(sizeof(T) > 1)
{
  return t;
}
template <Pos T>
T w7_constrained_param(T t) {
  return t;
}
template <class T>
concept W7D = requires(T t) {
  t + t;
  { t } -> Pos;
};

// W8: out-of-line template heads, explicit instantiations, deduction guides, TTP.
template <class T>
struct X8 {
  static int s;
  void f();
  template <class U>
  void g(U u);
};
template <class T>
int X8<T>::s = 1;
template <class T>
void X8<T>::f() {}
template <class T>
template <class U>
void X8<T>::g(U u) {
  (void)u;
}
template class X8<int>;
extern template class X8<double>;

template <class T>
struct V8 {
  V8(T);
};
template <class T>
V8(T) -> V8<T>;
V8(int) -> V8<int>;

template <template <class U> class P>
struct TtpHolder {};

// SF3: alias template, variable template, partial spec with requires.
template <class T>
using PtrAlias = T*;
template <class T>
T var_tmpl = T(3);
template <class T>
struct PS {};
template <class T>
  requires Pos<T>
struct PS<T*> {
  T v;
};

// W9: range-for (plain, with init, with structured binding) & deduced new[].
struct KV {
  int k;
  int v;
};
void w9_range_for() {
  int ar3[3] = {1, 2, 3};
  for (int x : ar3) {
    (void)x;
  }
  for (int i = 0; int x : ar3) {
    (void)i;
    (void)x;
  }
  KV pairs[2] = {{1, 2}, {3, 4}};
  for (auto [k, v] : pairs) {
    (void)k;
    (void)v;
  }
  int* dyn = new int[]{1, 2};
  delete[] dyn;
}

// W10: explicit-object `this->get()`, `p->get()`, `sp->get()`, and written `(*p).get()`.
struct E10 {
  int v;
  int get(this const E10& s) { return s.v; }
  int via_this() const { return this->get(); }
};
struct E10Ptr {
  E10* p;
  E10* operator->() const { return p; }
};
int w10_calls(E10* p, E10Ptr sp) {
  return p->get() + sp->get() + (*p).get();
}

// SF6: dependent paren-list `T t(1, 2)`, C++20 paren aggregate `N::T a(1, 2)`,
// aggregate `N::T{a}`, and constructor `M2(3, 4)` are all `construction`.
template <class T>
void sf6_dep() {
  T t(1, 2);
  (void)t;
}
void sf6_nondep(int a) {
  N::T x = N::T{a, 2};
  N::T y(a, 2);
  M2 z = M2(3, 4);
  double d = double(a);
  (void)x;
  (void)y;
  (void)z;
  (void)d;
}
