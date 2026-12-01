namespace acme { namespace d { int x() { return 0; } } }
namespace legacy { namespace d { extern "C" int cfun(); } int d::cfun() { return 1; } }
