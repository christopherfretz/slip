namespace acme { int x() { return 0; } }
namespace legacy { namespace d { template <class T> int g(T) { return 0; } } template <> int d::g<int>(int) { return 1; } }
int u() { return legacy::d::g(1); }
