namespace acme { int a(); }
int u() { return acme::a(); }
namespace acme { __attribute__((error("boom"))) int a(); }
