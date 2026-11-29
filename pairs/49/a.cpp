int g(int);
int f() { g(1); struct L { int m : 3; }; return sizeof(L); }
