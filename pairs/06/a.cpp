int g(int);
int f() { g(1); struct L { int m = 1; }; return L().m; }
