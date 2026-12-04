namespace acme { int a() { return 1; } }
namespace acme { int b() { return 2; } }
int u() { return acme::a(); }
