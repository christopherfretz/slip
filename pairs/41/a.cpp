int g(int);
int f() { g(1); alignas(8) int v = 0; return v; }
