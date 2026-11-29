namespace legacy {
struct Y { int v; };
#ifdef EARLY
}
#endif
namespace detail {
struct W { int v; };
}
#ifndef EARLY
}
#endif
