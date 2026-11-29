int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

struct O { struct In; };
struct O::In { int v; };
struct Z { int v; };
}
