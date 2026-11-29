int g(int);
int f() { g(1); struct L final { }; return sizeof(L); }
