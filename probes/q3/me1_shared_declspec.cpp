int f(int);
#ifdef B
char f(long);
#endif
template <class T> struct C { decltype(f(T())) g(), h(); int k = 0; static int z; };
#ifndef B
char f(long);
#endif
template <class T> decltype(f(T())) C<T>::g() { return 0; }
template <class T> decltype(f(T())) C<T>::h() { return 0; }
template <class T> int C<T>::z = 0;
