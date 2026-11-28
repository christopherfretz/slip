// A concept and a requires-clause naming old-root entities, and a requires-expression whose call
// is ADL-only (empty found set at the definition). All of it moves together; nothing needs an
// edit. R9 as written: "if the set is split or EMPTY, refuse(dependent_split)" with no condition
// that the name needs an edit -> refused although the post-image is the same program.
#ifdef POST
namespace acme {
#else
namespace legacy {
#endif
  struct W { int v; friend constexpr int print(const W &w) { return w.v; } };
  template <class T> concept Printable = requires(const T &t) { print(t); };     // ADL only
  template <class T> requires Printable<T> constexpr int show(const T &t) { return print(t); }
  static_assert(show(W{3}) == 3);
}
int main() {}
