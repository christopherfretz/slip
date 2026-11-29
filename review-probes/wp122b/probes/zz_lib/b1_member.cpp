char f(int);
template<class T> struct S {
    template<class U> auto m(U u) -> decltype(f(u));
};
#ifdef B
long f(long);
#endif
template<class T>
template<class U>
auto S<T>::m(U u) -> decltype(f(u)) { return f(u); }
S<int> s;
