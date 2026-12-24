namespace other { extern "C" int w(int); }
namespace third { extern "C" int w(int); }
namespace legacy { extern "C" int w(int a) { return a; } }
namespace legacy { extern "C" int w(int); int m() { return w(1) + other::w(1) + third::w(1); } }
int main() { return legacy::m(); }
