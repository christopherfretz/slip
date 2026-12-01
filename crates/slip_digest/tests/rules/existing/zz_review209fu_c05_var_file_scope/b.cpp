namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" { extern int cvar; } } }
int acme::d::cvar = 1;
