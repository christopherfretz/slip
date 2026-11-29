int g(int);
int f() { g(1); struct L { virtual void m() {} }; return sizeof(L); }
