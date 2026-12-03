namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
namespace legacy { using namespace AL; inline int g() { return v; } }
int main() { return legacy::g(); }
