#define MX(a) a
namespace q::r {
template <class T, class Q, void *P> constexpr int V = 0;
template <class T, void_t<MX(typename T::X)> *P> constexpr int V<T, int, P> = 1;
}
static_assert(q::r::V<n::S, int, nullptr> == 1);
