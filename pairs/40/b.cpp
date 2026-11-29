int g(int);
int f() { g(1); auto l = [] () { return 1; }; return l(); }
