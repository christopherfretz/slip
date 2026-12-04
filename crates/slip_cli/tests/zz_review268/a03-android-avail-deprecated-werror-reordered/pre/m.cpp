namespace legacy __attribute__((availability(android, introduced=21, deprecated=24))) { int a() { return 1; } }
namespace legacy { int b() { return 2; } }
int u() { return legacy::b(); }
