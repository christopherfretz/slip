namespace acme { int x() { return 0; } }
namespace acme { namespace v2 { namespace d { extern "C" int cfun(); } int d::cfun() { return 1; } } }
