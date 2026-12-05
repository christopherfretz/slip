namespace acme {}
namespace legacy { int s() { return 1; } int t() { return 2; } }
int u() { return legacy::s() + legacy::t(); }
