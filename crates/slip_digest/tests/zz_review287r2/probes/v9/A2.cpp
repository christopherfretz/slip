#if __clang_minor__ == 99
#define LEAKMX(x) x
#endif
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKMX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef LEAKMX
#undef __clang_minor__
#define __clang_minor__ 1
