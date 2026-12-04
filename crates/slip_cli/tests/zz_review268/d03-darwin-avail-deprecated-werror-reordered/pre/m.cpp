namespace legacy __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int a() { return 1; } }
namespace legacy { int b() { return 2; } }
int u() { return legacy::b(); }
