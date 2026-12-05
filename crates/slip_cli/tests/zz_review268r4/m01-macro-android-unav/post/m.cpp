#define UNAV __attribute__((availability(android, unavailable)))
namespace acme { UNAV int a() { return 1; } }
int u() { return acme::a(); }
