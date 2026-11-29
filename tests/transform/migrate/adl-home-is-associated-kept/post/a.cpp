namespace acme {
struct T {
  int v;
};
constexpr int hook(T t) { return t.v + 1; }
}
constexpr int call() {
  acme::T t{4};
  return hook(t);
}
static_assert(call() == 5);
