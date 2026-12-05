#define MX(x) x
template<class O> struct Outer {};
template<> struct Outer<int> {
struct Host {
template<class T, class R, void *P> static constexpr int V = 0;
template<class T, void_t<MX(typename T::X)> *P> static constexpr int V<T, int, P> = 1;
};
};
static_assert(Outer<int>::Host::V<n::S, int, nullptr> == 1);
