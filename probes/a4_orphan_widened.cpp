template <class T> void f(T);
template <class U> struct S { template <class T> static auto m(T) -> decltype(f<T>)*; };
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
S<int> s;
template <class U> template <class T> auto S<U>::m(T) -> decltype(f<T>)* { return nullptr; }
