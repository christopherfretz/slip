namespace legacy __attribute__((visibility("hidden"))) { inline namespace v1 { int f() { return 1; } } }
int u() { return legacy::f(); }
