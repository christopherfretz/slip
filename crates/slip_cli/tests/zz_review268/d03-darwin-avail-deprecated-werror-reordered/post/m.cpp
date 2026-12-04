namespace acme { int a() { return 1; } }
namespace acme __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int b() { return 2; } }
int u() { return acme::b(); }
