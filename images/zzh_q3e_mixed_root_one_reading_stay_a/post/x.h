namespace legacy {
struct A { int v; };
}
#ifdef O
namespace legacy {
#endif
namespace detail {
struct Y { int v; };
}
#ifdef O
}
#endif
namespace acme {
struct B { int v; };
}
