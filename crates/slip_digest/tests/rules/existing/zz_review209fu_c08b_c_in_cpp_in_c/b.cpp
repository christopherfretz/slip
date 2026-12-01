namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" { extern "C++" { extern "C" int cfun(); } } } int d::cfun() { return 1; } }
