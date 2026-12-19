namespace n {
template <class U> void f(U);
template <class T> void t(T x) { f<T>(x); }
}
