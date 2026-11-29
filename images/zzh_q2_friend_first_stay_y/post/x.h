int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

struct C { int v; friend int ff(C c); };
int ff(C c) { return c.v; }
struct Z { int v; };
}
