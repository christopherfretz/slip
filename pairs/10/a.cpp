int g(int);
void f() { g(1); struct L { static_assert(sizeof(int) == 4, "x"); }; }
