int gint = 0;
namespace other { int oo = 1; }
namespace acme {
} namespace legacy { struct Y { int v; }; } namespace acme {
struct W { struct { int as; }; union { int bs; }; };
inline int ua() { return W{}.as + W{}.bs; }
struct Z { int v; };
}
