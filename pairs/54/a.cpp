int g(int);
int f() { g(1); return [](auto v) { return 0; }(1); }
