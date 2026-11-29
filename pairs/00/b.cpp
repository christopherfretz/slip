int g(int);
void f() noexcept(sizeof(char) == 1) { g(1); }
