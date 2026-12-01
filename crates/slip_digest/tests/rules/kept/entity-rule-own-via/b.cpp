namespace legacy { int t() { return 2; } }
namespace acme { int s() { return 1; } }
int u() { return acme::s() + legacy::t(); }
