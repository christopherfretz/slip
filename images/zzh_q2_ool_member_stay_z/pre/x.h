int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
struct Y2 { int m(); };
int Y2::m() { return 1; }
struct Z { int v; };
}
