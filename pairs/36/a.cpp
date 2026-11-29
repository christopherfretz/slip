int g(int);
int f() { g(1); return [](int v = 1) { return v; }(); }
