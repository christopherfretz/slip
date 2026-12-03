namespace acme { int a() { return 1; } }
namespace [[deprecated("old")]] acme { int b() { return 2; } }
int u() { return acme::b(); }
