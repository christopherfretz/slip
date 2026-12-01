namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int cfun(); } }
int legacy::d::cfun() { return 1; }
