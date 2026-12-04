namespace legacy __attribute__((visibility("hidden"))) { int f(); }
namespace legacy { int f() { return 1; } }
int u() { return legacy::f(); }
