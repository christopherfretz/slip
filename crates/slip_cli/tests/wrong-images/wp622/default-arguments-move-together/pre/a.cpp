namespace legacy::a { extern "C" int c(int = 5); }
namespace legacy::b { extern "C" int c(int = 7); }
namespace legacy::a { extern "C" int c(int a) { return a; } }
int main() { return legacy::a::c() * 10 + legacy::b::c(); }
