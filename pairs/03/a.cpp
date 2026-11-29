int g(int);
void f() noexcept(sizeof(int) == 4) { g(1); }
