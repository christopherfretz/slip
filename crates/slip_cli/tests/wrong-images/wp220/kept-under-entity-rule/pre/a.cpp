namespace legacy { inline int s() { return 0; } inline int m() { return 1; } }
namespace acme { inline int z() { return 3; } }
int u() { return legacy::s() + legacy::m() + acme::z(); }
