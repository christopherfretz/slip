namespace legacy __attribute__((visibility("hidden"))) { namespace inner { int f() { return 1; } } }
int u() { return legacy::inner::f(); }
