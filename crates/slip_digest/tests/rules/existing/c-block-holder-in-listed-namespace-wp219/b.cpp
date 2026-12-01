struct Pair { int p, q; };
namespace acme { namespace newlib { extern "C" { auto [p, q] = Pair{1, 2}; } } int g() { return 1; } }
