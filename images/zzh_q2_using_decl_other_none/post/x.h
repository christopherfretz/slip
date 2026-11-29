int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
using other::oo;
struct Z { int v; };
}
