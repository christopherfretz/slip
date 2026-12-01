int h(long) { return 1; }
namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" { extern "C++" int cppfun(); } } int h(int) { return 2; } int d::cppfun() { return h(1); } }
int main() { return acme::d::cppfun(); }
