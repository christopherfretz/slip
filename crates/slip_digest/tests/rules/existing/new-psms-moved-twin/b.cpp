namespace acme { int z() { return 1; } int y() { return 2; } }
namespace modern { int z() { return 3; } }
int u() { return acme::z() + acme::y() + modern::z(); }
