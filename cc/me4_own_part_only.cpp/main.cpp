int f(int);
#ifdef B
char f(long);
#endif
template <class T> struct C { int g(), h(decltype(f(T())) = 0); int k; };
#ifndef B
char f(long);
#endif
template <class T> int C<T>::g() { return 0; }
template <class T> int C<T>::h(decltype(f(T()))) { return 0; }
