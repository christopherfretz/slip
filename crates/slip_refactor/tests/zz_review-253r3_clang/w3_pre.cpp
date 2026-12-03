namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL3 = ::y;
namespace legacy { inline namespace v1 { namespace AL3 = ::x; } }
namespace legacy { inline namespace v1 { using namespace AL3; inline int g() { return v; } } }
int main() { return legacy::g(); }
