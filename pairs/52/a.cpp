int g(int);
int f() { g(1); struct L { void m() {} }; return sizeof(L); }
