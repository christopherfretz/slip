namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace w { namespace AL = ::y; }
namespace legacy { namespace w { namespace AL = ::x; } }
namespace legacy { using namespace w::AL; inline int g() { return v; } }
int main() { return legacy::g(); }
