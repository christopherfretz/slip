int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
inline int g3() { struct L { int v; }; return L{}.v; }

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
