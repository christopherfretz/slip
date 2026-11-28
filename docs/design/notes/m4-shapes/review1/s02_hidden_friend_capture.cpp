// A hidden friend of a moving class, found by ADL from a staying caller. The populated acme
// has a generic to_string. R6a (iii)/(c2): `to_string` is declared in acme -> captured -> must be
// qualified -> a hidden friend has no qualified name -> refuse(adl_only), pin the class.
// But kept as written, the post-image calls the same hidden friend (non-template wins).
namespace acme { template <class T> constexpr int to_string(const T &) { return 2; } }  // dependency
#ifdef POST
namespace acme { struct Mine { friend constexpr int to_string(const Mine &) { return 1; } }; }
static_assert(to_string(acme::Mine{}) == 1);     // global, staying caller, kept unqualified
#else
namespace legacy { struct Mine { friend constexpr int to_string(const Mine &) { return 1; } }; }
static_assert(to_string(legacy::Mine{}) == 1);
#endif
int main() {}
