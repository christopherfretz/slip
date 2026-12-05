#define MX(x) x
template<class O> struct Outer {};
template<> struct Outer<int> {
struct Host {
template<class T, class R, void *P> struct W {};
template<class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
};
};
static_assert(Outer<int>::Host::W<n::S, int, nullptr>::v == 1);
