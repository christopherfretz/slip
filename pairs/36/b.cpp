int g(int);
int f() { g(1); return [](int v = 2) { return v; }(); }
