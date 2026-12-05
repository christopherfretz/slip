#define MX(x) x
struct Key { int value; };
template <class> struct MakeKey { using type = Key; };
template <class U> using KeyType = typename MakeKey<void_t<U>>::type;
template <class T, class Q, Key K> struct W {};
template <class T, KeyType<MX(typename T::X)> K>
struct W<T, int, K> { static constexpr int v = 1; };
static_assert(W<n::S, int, Key{1}>::v == 1);
