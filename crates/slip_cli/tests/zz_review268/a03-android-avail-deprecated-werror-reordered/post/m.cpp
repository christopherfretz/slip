namespace acme { int a() { return 1; } }
namespace acme __attribute__((availability(android, introduced=21, deprecated=24))) { int b() { return 2; } }
int u() { return acme::b(); }
