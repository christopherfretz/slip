int g(int);
int f() { g(1); struct L { int m = 0; }; L l; return l.m; }
