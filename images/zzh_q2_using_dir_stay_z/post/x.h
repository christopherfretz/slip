int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
using namespace other;

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
