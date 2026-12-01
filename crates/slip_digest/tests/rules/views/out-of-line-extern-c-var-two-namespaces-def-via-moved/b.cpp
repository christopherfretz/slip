namespace acme { namespace e { extern "C" { extern int cvar; } int h() { return 2; } } }
namespace acme { namespace d { extern "C" { extern int cvar; } int h() { return 3; } } }
namespace acme { int d::cvar = h(); }
int main() { return acme::d::cvar; }
