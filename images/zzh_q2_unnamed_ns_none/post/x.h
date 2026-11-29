int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
namespace { int un() { return 4; } }
inline int cu() { return un(); }
struct Z { int v; };
}
