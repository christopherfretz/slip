int g(int);
void f() { g(1); static_assert(sizeof(int) == 4, "x"); }
