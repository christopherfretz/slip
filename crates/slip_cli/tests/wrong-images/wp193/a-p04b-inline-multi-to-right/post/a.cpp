namespace acme { inline namespace v2 {
inline int f() { return 1; }
} }
namespace acme { namespace [[deprecated]] v2 {
inline int g() { return 2; }
} }
