namespace legacy {
#ifdef V2
namespace v2 {
#endif
struct Y { int v; };
#if defined(V2) && defined(EARLY)
}
#endif
struct Z { int v; };
#if defined(V2) && !defined(EARLY)
}
#endif
struct W { int v; };
}
