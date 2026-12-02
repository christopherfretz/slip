namespace legacy { inline int s() { return 0; } }
namespace acme { inline int m() { return 1; } }
int u() { return legacy::s() + acme::m(); }
