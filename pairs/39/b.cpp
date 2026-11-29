int g(int);
int f() { g(1); auto l = [v = 1]() { return v; }; return l(); }
