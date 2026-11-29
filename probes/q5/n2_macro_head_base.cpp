template <class T> struct Bx {};
int f(int);
#ifdef B
char f(long);
#endif
#define HEAD(n) struct n : Bx<decltype(f(T()))> { int m = 1;
template <class T> HEAD(S) };
S<long> s;
