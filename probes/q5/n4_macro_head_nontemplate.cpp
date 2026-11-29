template <class T> struct Bx {};
int f(int);
char f(long);
#ifdef B
short f(short);
#endif
#define HEAD(n) struct n : Bx<decltype(f(1))> { int m = 1;
HEAD(S) };
