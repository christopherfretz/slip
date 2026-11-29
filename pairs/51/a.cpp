int g(int);
int f() { g(1); struct L { }; return sizeof(L); }
