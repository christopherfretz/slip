int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
struct C { friend struct FF; int v; };
struct FF { int v; };

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
