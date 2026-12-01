inline namespace acme::v2 {
inline int f() { return 1; }
}
namespace [[deprecated]] acme::v2 {
inline int g() { return 2; }
}
