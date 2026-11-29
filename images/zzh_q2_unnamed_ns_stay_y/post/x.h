int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

namespace { int un() { return 4; } }
inline int cu() { return un(); }
struct Z { int v; };
}
