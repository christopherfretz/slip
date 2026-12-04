namespace legacy __attribute__((visibility("hidden"))) { int f(); }
namespace legacy { }
int legacy::f() { return 1; }
