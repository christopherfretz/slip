int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

using other::oo;
struct Z { int v; };
}
