namespace acme { int a() { return 1; } }
namespace acme __attribute__((availability(macos, unavailable))) { int b() { return 2; } }
int u() { return acme::b(); }
