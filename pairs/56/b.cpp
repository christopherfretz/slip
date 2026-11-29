int g(int);
int f() { g(1); if constexpr (true) { return 1; } else { return 3; } }
