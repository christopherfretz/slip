#define MX(x) x
template<class O> struct Host {};
template<> struct Host<int> {
template<class T, class R, void *P> static constexpr int V = 0;
template<class T, void_t<MX(typename T::X)> *P> static constexpr int V<T, int, P> = 1;
};
using Selected = Host<int>;
static_assert(Selected::V<n::S, int, nullptr> == 1);
