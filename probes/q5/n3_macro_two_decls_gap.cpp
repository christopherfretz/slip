int f(int);
#ifdef B
char f(long);
#endif
template <class T> int g(T t);
#define TWO(n) template <class T> struct n { int m = 1; static_assert(sizeof(f(T())) >= 1); int k = 2; };
TWO(S)
S<long> s;
