#define MX(x) x
struct Host {
template <class... U> using VT = void_t<U...>;
template <class T, class Q, void *P> struct W {};
template <class T, VT<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
};
static_assert(Host::W<n::S, int, nullptr>::v == 1);
