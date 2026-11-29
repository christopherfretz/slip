int g(int);
bool f() { g(1); auto l = []() noexcept(true) {}; return noexcept(l()); }
