char f(int);
template <class T, int N> struct P;
template <class T> struct P<T*, sizeof(f(T()))>;
#ifdef B
long f(long);
#endif
template <class T> struct P<T*, sizeof(f(T()))> { int x; };
