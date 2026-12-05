namespace acme { int a(); }
int u() { return acme::a(); }
namespace acme { int a() __attribute__((availability(android, introduced=31))); }
