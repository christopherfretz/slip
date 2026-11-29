// WP-156 fix round 4 (ruling 3): a lambda called in an expression no stream walks; its closure, call operator and locals are declared in that expression, so their names are not written and not refused.
namespace legacy {
template <int N> struct W {};
W<sizeof(char[([] { return 4; }())])> w;
}
