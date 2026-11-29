int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

inline int g3() { struct L { int v; }; return L{}.v; }
struct Z { int v; };
}
