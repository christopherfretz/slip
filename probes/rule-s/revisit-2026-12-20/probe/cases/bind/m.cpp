namespace lib {
struct P { int a; int b; int c; };
template <class... X> int sum(X... x) { return (0 + ... + x); }
template <class U> int bind(U u) {
  auto [a, ...rest] = u;
  return a + sum(rest...);
}
template <class U> int bind_lambda(U u) {
  return [&] { auto [a, ...rest] = u; return a; }();
}
int ua() { return bind<P>(P{1, 2, 3}) + bind_lambda<P>(P{1, 2, 3}); }
}
