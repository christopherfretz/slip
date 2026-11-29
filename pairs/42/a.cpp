int g(int);
struct B1 { int a; }; struct B2 { int a; };
int f() { g(1); struct L : B1 {}; return sizeof(L); }
