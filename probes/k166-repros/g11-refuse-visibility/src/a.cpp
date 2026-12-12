namespace legacy {
inline int f() { return 1; }
}
using namespace legacy;
int user() { return f() + legacy::f(); }
namespace legacy {
namespace sys { inline int k() { return 2; } }
}
int other() { return legacy::sys::k(); }
