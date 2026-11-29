int g(int);
int f() { g(1); return [](const auto& v) { return 0; }(1); }
