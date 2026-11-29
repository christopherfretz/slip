int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
struct C { int v; friend int ff(C c); };
int ff(C c) { return c.v; }

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
