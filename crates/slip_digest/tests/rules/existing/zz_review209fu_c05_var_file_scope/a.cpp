namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" { extern int cvar; } } }
int legacy::d::cvar = 1;
