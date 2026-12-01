namespace acme { namespace e { extern "C" int cfun(); } }
namespace acme { namespace d { extern "C" int cfun(); } }
namespace acme { int d::cfun() { return 1; } }
