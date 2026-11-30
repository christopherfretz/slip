namespace acme { int y() { return 2; } static int s() { return 4; } }
namespace modern { int z() { return 3; } }
int u() { return acme::y() + acme::s() + modern::z(); }
