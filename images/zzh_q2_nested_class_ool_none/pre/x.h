int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
struct O { struct In; };
struct O::In { int v; };
struct Z { int v; };
}
