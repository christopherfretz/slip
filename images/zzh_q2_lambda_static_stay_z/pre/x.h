int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
static auto lam2 = [](int i) { return i; };
int ul() { return lam2(1); }
struct Z { int v; };
}
