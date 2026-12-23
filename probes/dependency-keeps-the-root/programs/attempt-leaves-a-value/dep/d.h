#pragma once
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T, class U> struct with { using type = U; };
int touch(...);
namespace legacy { template <class T, int = sizeof(K<typename with<T, int>::type>)> typename T::none touch(const T &); }
