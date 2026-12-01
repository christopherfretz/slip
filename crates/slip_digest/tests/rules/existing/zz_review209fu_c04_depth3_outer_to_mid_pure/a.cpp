namespace acme { int x() { return 0; } }
namespace legacy { namespace a { namespace b { extern "C" int cfun(); } } int a::b::cfun() { return 1; } }
