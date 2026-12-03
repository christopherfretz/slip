int v = 9;
namespace legacy { namespace a { inline int v = 1; } }
namespace legacy { namespace a { inline int w = 2; } }
namespace legacy { using namespace legacy::a; inline int g() { return v * 10 + w; } }
int main() { return legacy::g(); }
