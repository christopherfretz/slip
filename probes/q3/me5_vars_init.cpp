int f(int);
#ifdef B
char f(long);
#endif
int a = sizeof(f(1L)), b = sizeof(f(2L)), c = 3;
struct P { int m; } p{sizeof(f(1L))}, q{4};
