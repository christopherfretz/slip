namespace legacy __attribute__((deprecated("old"))) { int a() { return 1; } }
namespace legacy { int b() { return 2; } }
int u() { return legacy::b(); }
