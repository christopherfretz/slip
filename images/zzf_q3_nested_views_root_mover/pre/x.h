namespace legacy {
struct M { int v; };
#ifdef V2
inline namespace v2 {
#endif
namespace detail {
int s2();
}
#ifdef V2
}
#endif
}
