namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
namespace legacy { namespace B = AL; inline int g() { return B::v; } }
int main() { return legacy::g(); }
