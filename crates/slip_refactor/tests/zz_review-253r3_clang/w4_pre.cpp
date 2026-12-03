namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace w { namespace AL = ::y; }
namespace legacy { namespace w { namespace AL = ::x; } }
namespace legacy { inline int g() { using namespace w::AL; return v; } }
int main() { return legacy::g(); }
