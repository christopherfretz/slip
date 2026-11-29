int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
struct O { struct In; };
struct O::In { int v; };

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
