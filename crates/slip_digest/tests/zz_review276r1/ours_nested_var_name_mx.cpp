#define MX(a) a
namespace outer::middle::inner {
template <class T, class Q, void *P> constexpr int V = 0;
template <class T, void_t<typename T::MX(X), typename T::MX(X)> *P>
constexpr int V<T, int, P> = 1;
}
static_assert(outer::middle::inner::V<n::S, int, nullptr> == 1);
