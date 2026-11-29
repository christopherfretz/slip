int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

static auto lam2 = [](int i) { return i; };
int ul() { return lam2(1); }
struct Z { int v; };
}
