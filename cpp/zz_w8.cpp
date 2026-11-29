extern "C" int printf(const char*, ...);
// W8-9
namespace b { bool on(long) { return false; } void g() { bool on(int); (void)0; } }
namespace b { }
bool b_on_int_defined_elsewhere(int);
int w89() { return b::on(7) ? 1 : 2; } // 2 iff b::on(long) chosen
// W8-4c
namespace a { extern "C" bool con(int); }
namespace bb { extern "C" bool con(int); bool con(long) { return false; } }
extern "C" bool con(int) { return true; }
int w84c() { return bb::con(7) ? 1 : 2; } // 1 iff extern C con(int)
// W8-7
namespace n { enum E { X = 7 }; bool adl(E) { return true; } }
namespace m { bool adl(int) { return false; } }
using namespace m;
int w87() { return adl(n::X) ? 1 : 2; } // 1 iff n::adl
// W8-3b
namespace ns { inline namespace v1 { bool g(long) { return false; } inline namespace v2 { bool g(int) { return true; } } } }
int w83b() { return ns::g(7) ? 1 : 2; } // 1 iff v2::g(int)
// W8-2d
struct Bs { bool on(int) { return true; } };
struct D : Bs { bool on(long) { return false; } };
int w82d() { D d; return d.on(7) ? 1 : 2; } // 2 iff D::on(long)
// W8-22 on(bool) called with 7 -> param true
int main() { printf("w89=%d w84c=%d w87=%d w83b=%d w82d=%d\n", w89(), w84c(), w87(), w83b(), w82d()); }
