namespace acme { int x() { return 0; } }
namespace legacy { inline namespace v1 { namespace d { extern "C" int cfun(); } } int d::cfun() { return 1; } }
