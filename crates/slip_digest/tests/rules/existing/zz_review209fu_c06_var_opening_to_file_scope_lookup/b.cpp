int k = 1;
namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" { extern int cvar; } } int k = 2; }
int acme::d::cvar = k;
int main() { return acme::d::cvar; }
