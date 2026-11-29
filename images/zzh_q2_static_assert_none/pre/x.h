int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
static_assert(sizeof(int) >= 2);
struct Z { int v; };
}
