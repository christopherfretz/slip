int g(int);
long f() { g(1); return [](int v) -> int { return v; }(1); }
