namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AM = ::y;
namespace acme { namespace AM = ::x; }
namespace legacy { using namespace AM; inline int g() { return v; } }
int main() { return legacy::g(); }
