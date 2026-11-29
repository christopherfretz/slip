int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
using namespace other;
struct Z { int v; };
}
