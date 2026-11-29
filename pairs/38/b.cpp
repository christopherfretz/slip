int g(int);
bool f() { g(1); auto l = []() noexcept(false) {}; return noexcept(l()); }
