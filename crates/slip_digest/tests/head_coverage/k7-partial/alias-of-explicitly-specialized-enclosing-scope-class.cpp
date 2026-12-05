#define MX(x) x
template<class O> struct Host {};
template<> struct Host<int> {
template<class T, class R, void *P> struct W {};
template<class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
};
using Selected = Host<int>;
static_assert(Selected::W<n::S, int, nullptr>::v == 1);
