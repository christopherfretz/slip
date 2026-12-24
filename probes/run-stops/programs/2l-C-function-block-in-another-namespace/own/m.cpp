namespace legacy { extern "C" int cf(int x) { return x; } }
namespace app { extern "C" { int g() { int cf(int); return cf(7); } } }
int main() { return app::g(); }
