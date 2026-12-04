namespace legacy { __attribute__((weak)) int a() { return 1; } }
int u() { return legacy::a(); }
