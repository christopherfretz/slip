extern "C++" {
namespace acme {
inline int f() { return 1; }
}
}
namespace [[deprecated]] acme {
inline int g() { return 2; }
}
