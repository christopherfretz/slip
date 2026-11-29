int g(int);
int f() { g(1); struct L { int m; }; return sizeof(L); }
