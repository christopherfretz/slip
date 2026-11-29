int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

struct C { friend struct FF; int v; };
struct FF { int v; };
struct Z { int v; };
}
