int k = 1;
namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" { extern int cvar; } } int k = 2; int d::cvar = k; }
int main() { return legacy::d::cvar; }
