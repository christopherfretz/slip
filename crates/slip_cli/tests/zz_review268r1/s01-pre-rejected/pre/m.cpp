namespace legacy __attribute__((unavailable("x"))) { int a() { return 1; } }
int u() { return legacy::a(); }
