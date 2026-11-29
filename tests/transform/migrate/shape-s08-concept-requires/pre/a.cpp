namespace legacy {
struct W {
  int v;
  friend constexpr int print(const W &w) { return w.v; }
};
template <class T>
concept Printable = requires(const T &t) { print(t); };
template <class T>
requires Printable<T>
constexpr int show(const T &t) {
  return print(t);
}
static_assert(show(W{3}) == 3);
}
