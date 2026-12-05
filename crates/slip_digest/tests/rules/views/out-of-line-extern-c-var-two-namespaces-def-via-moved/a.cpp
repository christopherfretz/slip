namespace acme { namespace e { extern "C" { extern int cvar; } int h() { return 2; } } }
namespace legacy { namespace d { extern "C" { extern int cvar; } int h() { return 3; } } }
namespace legacy { int d::cvar = h(); }
int main() { return legacy::d::cvar; }
