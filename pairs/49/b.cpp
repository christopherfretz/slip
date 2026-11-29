int g(int);
int f() { g(1); struct L { int m : 4; }; return sizeof(L); }
