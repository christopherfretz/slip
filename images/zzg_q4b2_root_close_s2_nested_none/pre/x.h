namespace legacy {
struct Y { int v; };
#ifdef EARLY
}
#endif
namespace detail {
struct W { int v; };
int w2();
}
#ifndef EARLY
}
#endif
namespace legacy {
struct T { int v; };
}
