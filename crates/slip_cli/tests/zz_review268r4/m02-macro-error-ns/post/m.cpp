#define BOOM __attribute__((error("boom")))
namespace acme BOOM { int a() { return 1; } }
int u() { return acme::a(); }
