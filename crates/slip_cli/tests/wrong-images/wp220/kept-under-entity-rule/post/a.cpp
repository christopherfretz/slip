namespace legacy { inline int m() { return 1; } }
namespace acme { inline int z() { return 3; } inline int s() { return 0; } }
int u() { return acme::s() + legacy::m() + acme::z(); }
