template <class T, class Q, void *P> struct W {};
template <class T, void_t<__FILE_NAME__(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef __FILE_NAME__
