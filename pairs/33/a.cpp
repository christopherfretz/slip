int g(int);
int f() { g(1); struct L { static int m(int a = 1) { return a; } }; return L::m(); }
