int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
struct C { friend struct FF; int v; };
struct FF { int v; };
struct Z { int v; };
}
