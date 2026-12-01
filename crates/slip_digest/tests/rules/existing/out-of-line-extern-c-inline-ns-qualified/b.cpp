namespace acme { int x() { return 0; } }
namespace acme { inline namespace v1 { extern "C" int cfun(); } int v1::cfun() { return 1; } }
