int g(int);
int f() { g(1); auto l = [] [[nodiscard]] () { return 1; }; return l(); }
