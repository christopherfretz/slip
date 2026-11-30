namespace legacy { int g() { return 1; } }
namespace acme { namespace { int s() { return 9; } } int y() { return 2; } int z() { return 3; } int u() { return s(); } }
