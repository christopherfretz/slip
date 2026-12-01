namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int (*cv)(); } int (*d::cv)() = [] { return 1; }; }
