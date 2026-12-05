#define MX(a) a
template <class Q> struct Host {
  template <class T, class Z, void *P> struct W {};
  template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
};
static_assert(Host<int>::W<n::S, int, nullptr>::v == 1);
