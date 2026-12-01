int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" { extern "C++" int cppfun(); } } int d::cppfun() { return h(1); } int h(int) { return 2; } }
int main() { return legacy::d::cppfun(); }
