namespace legacy __attribute__((visibility("default"))) { int f() { return 1; } }
int u() { return legacy::f(); }
