int g(int);
int f() { g(1); struct L { int m = 2; }; return L().m; }
