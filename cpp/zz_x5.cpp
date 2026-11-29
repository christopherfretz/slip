// x5-3: qualified lookup of a::on finds a::on(int) in a's inline namespace set
// before any using-directive is considered ([namespace.qual]/2), so it is unique in C++.
namespace b { bool on(long); }
namespace a { inline namespace v1 { using namespace b; } bool on(int); }
static_assert(sizeof(a::on(7)) == 1);
namespace b2 { bool on(int); }
namespace a2 { inline namespace v1 { using namespace b2; } }
bool t2() { return a2::on(7); } // x5-13: found only through the using-directive
namespace b3 { bool on(long); }
namespace a3 { inline namespace v1 { using b3::on; } bool on(int); }
bool t3() { return a3::on(7); } // x5-5: both found, overload resolution picks on(int)
