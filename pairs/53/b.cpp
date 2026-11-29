int g(int);
int f() { g(1); struct L { int m{}; }; L l; return l.m; }
