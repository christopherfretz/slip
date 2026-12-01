extern "C" {
namespace legacy { struct S { static int g() { extern int f(double); return f(1.0); } }; }
}
int u() { return legacy::S::g(); }
