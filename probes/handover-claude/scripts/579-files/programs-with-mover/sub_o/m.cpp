namespace legacy { namespace a { template<class T> struct V { }; } using namespace a; template<> struct V<int> { }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
