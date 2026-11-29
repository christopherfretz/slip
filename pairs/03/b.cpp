int g(int);
void f() noexcept(sizeof(int) == 8) { g(1); }
