namespace acme { int x() { return 0; } }
namespace legacy { int y() { return 0; } }
namespace acme { namespace d { extern "C" int cfun(); } int d::cfun() { return 1; } }
