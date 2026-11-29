int g(int);
long f() { g(1); return [](int v) -> long { return v; }(1); }
