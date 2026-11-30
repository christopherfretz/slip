namespace acme { int g() { return 1; } namespace sub { } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + modern::z(); }
