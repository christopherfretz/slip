namespace legacy __attribute__((visibility("hidden"))) { inline int f(); }
namespace legacy { inline int f() { return 1; } }
int (*p)() = &legacy::f;
