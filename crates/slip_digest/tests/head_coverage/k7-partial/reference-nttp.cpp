#define MX(x) x
template <class> struct MakeRef { using type = int; };
template <class U> using RefType = typename MakeRef<void_t<U>>::type;
inline int held = 0;
template <class T, class Q, int &R> struct W {};
template <class T, RefType<MX(typename T::X)> &R>
struct W<T, int, R> { static constexpr int v = 1; };
static_assert(W<n::S, int, held>::v == 1);
