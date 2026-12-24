struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class U> auto wrap(U u) -> decltype(hit(u));
template <class U> using al = decltype(miss(U()));
namespace acme { int hit(const K<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(al<T>() + wrap(T()))>::type> { static constexpr int v = 9; };
