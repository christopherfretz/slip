int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
struct W { struct { int as; }; union { int bs; }; };
inline int ua() { return W{}.as + W{}.bs; }
} namespace legacy { struct Z { int v; }; } namespace acme {
}
