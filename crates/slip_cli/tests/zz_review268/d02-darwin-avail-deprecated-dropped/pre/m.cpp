namespace legacy { int a() { return 1; } }
namespace legacy __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int b() { return 2; } }
int u() { return legacy::a(); }
