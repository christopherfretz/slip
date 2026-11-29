int f(int);
#ifdef B
char f(long);
#endif
struct P { int x, y; };
auto [a, b] = P{(int)sizeof(f(1L)), 2};
int c = a;
