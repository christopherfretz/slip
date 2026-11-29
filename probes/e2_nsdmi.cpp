char f(int);
template <class T> char f(T*);
#ifdef B
long f(long);
#endif
template <class T> struct S { int x = sizeof(f(T())); int y = sizeof(&f<T>); };
S<long> s;
