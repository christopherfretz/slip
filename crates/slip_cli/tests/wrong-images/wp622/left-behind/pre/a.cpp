namespace legacy { extern "C" int w(int a) { return a; } }
namespace legacy { int m() { return legacy::w(1); } }
int main() { return legacy::m(); }
