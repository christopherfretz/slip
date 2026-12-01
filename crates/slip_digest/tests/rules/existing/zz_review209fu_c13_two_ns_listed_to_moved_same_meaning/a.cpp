namespace acme { namespace e { extern "C" int cfun(); } }
namespace legacy { namespace d { extern "C" int cfun(); } }
namespace acme { int e::cfun() { return 1; } }
