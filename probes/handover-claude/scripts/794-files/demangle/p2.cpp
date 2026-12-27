// A return type that names a member function by its own symbol.
namespace legacy {
struct L { int *stream(); };
template <class T> struct B {
  template <class P> static auto g(const T &t, L *l) -> decltype(P::get(t).m(t, l->stream())) { return P::get(t).m(t, l->stream()); }
};
struct R { bool m(int, int *) const { return true; } };
struct P { static R get(int); };
}
bool use(legacy::L *l) { return legacy::B<int>::g<legacy::P>(1, l); }
