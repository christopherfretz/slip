#ifndef SECOND
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(typename Y<T>::type())>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
#else
namespace acme { int hit(Any); }
#endif
