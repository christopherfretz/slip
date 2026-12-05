#define MX(a) a
template <class Q> struct Host {
  template <class T, class Z, void *P> static constexpr int V = 0;
  template <class T, void_t<MX(typename T::X), MX(typename T::X)> *P>
  static constexpr int V<T, int, P> = 1;
};
static_assert(Host<int>::V<n::S, int, nullptr> == 1);
