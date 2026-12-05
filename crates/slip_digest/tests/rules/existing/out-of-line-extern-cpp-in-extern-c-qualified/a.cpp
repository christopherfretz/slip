namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" { extern "C++" int cppfun(); } } int d::cppfun() { return 1; } }
