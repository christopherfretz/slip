namespace legacy { inline namespace __attribute__((visibility("protected"))) v1 { int f() { return 1; } } }
int u() { return legacy::f(); }
