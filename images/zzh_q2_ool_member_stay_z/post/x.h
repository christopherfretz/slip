int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
struct Y2 { int m(); };
int Y2::m() { return 1; }

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
