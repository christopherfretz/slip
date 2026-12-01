namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern int (*v)(); } int (*d::v)() = [] { return 1; }; }
