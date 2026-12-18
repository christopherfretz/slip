namespace other { struct W {}; template <class U> int g(U) { return 2; } }
namespace legacy { int s() { return 0; } }
namespace acme { int g(other::W) { return 1; } }
using namespace legacy;
template <class T> int u(T t) { return g(t) + s(); }
