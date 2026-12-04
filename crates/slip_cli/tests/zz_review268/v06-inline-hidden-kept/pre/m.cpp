namespace legacy __attribute__((visibility("hidden"))) { inline int f() { return 1; } }
int u() { return legacy::f(); }
int (*p)() = &legacy::f;
