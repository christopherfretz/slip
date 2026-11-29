
namespace a { int x = 7; }
namespace b { using namespace a; }
int y = b::x;
