namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int cfun(); } int d::cfun() { extern int g(); return g(); } namespace d { int g() { return 1; } } }
