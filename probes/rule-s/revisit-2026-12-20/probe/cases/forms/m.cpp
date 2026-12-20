namespace lib {
template <class...> struct list {};
int foo(int, int);
template <class... T> int head_only(int a) { return a; }
template <class... T> requires (sizeof...(T) > 0) int head_req(int a) { return a; }
template <class... T, list<T...> *P = nullptr> int head_default(int a) { return a; }
template <class... T> list<T...> *lead_ret(int a) { return nullptr; }
template <class... T> auto trail_ret(int a) -> list<T...> * { return nullptr; }
template <class... T> int noex(int a) noexcept(sizeof...(T) > 0) { return a; }
template <class... T> int defarg(int a, int b = sizeof...(T)) { return a + b; }
template <class... T> int trail_req(int a) requires (sizeof...(T) > 0) { return a; }
template <class... T> int own_param(int a, T... ts) { return a; }
template <class... T> struct C {
  int m;
  C(int a) : m(sizeof...(T)) {}
  int inclass_free(int a) { return a; }
  int outofline_free(int a);
  int inclass_uses(int a) { return a + sizeof...(T); }
  template <class U> int member_tmpl(U u) { return 1; }
};
template <class... T> int C<T...>::outofline_free(int a) { return a; }
#define CNT(X) sizeof...(X)
#define CNTT sizeof...(T)
template <class... T> int body_forms(int a) {
  int n = sizeof...(T);
  list<T...> l;
  using A = list<T...>;
  enum { N = sizeof...(T) };
  static_assert(sizeof...(T) >= 0);
  struct L { int g() { return sizeof...(T); } };
  void blockfn(T...);
  void (*fp)(T...) = nullptr;
  int m1 = CNT(T);
  int m2 = CNTT;
  bool b = requires { sizeof...(T); };
  try { } catch (list<T...> &) { }
  if (int y = sizeof...(T); y) { }
  return n;
}
template <class... T> int lambda_forms(int a, T... ts) {
  auto c1 = [ts...] { return 0; };
  auto c2 = [... xs = ts] { return 0; };
  auto c3 = [&] { return sizeof...(ts); };
  auto c4 = [](list<T...> *p) { return 0; };
  auto c5 = [](int q) -> list<T...> * { return nullptr; };
  auto c6 = [](int q = sizeof...(T)) { return q; };
  auto c7 = [] { return [] { return sizeof...(T); }(); };
  return a;
}
template <class U> int own_lambda_packs(U u) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  r += [](auto... v) { return 0; }(1, 2);
  r += [](auto...) { return 0; }(1, 2);
  r += []<class... X>() { return 0; }();
  r += []<int... I>() { return 0; }();
  r += [](int q = [](auto... w) { return 0; }(1)) { return q; }();
  return r;
}
template <class U> int defarg_lambda(U u, int d = [](auto... w) { return 0; }(1)) { return d; }
template <class U> int benchmark(U u) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  r += [](auto &&v) { return 0; }(1);
  return r;
}
int ua() {
  C<int, long> c(1);
  return head_only<int, long>(1) + head_req<int>(1) + head_default<int>(1) + (lead_ret<int>(1) != nullptr)
    + (trail_ret<int>(1) != nullptr) + noex<int>(1) + defarg<int>(1) + trail_req<int>(1) + own_param<int>(1, 2)
    + c.inclass_free(1) + c.outofline_free(1) + c.inclass_uses(1) + c.member_tmpl(1)
    + body_forms<int, long>(1) + lambda_forms<int, long>(1, 2, 3L) + own_lambda_packs<int>(1) + defarg_lambda<int>(1) + benchmark<int>(1);
}
}
