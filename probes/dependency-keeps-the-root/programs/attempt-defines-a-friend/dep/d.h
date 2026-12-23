#pragma once
template <class T> struct Tag { friend constexpr auto flag(Tag<T>); };
template <class T> struct Def { friend constexpr auto flag(Tag<T>) { return 1; } char c; };
template <class T, class U> struct with { using type = U; };
template <class T, int = (flag(Tag<T>{}), 0)> int seen(int) { return 50; }
template <class T> int seen(...) { return 7; }
int touch(...);
namespace legacy { template <class T, int = sizeof(Def<typename with<T, int>::type>)> typename T::none touch(const T &); }
