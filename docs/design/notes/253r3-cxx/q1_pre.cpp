// residual of SF-H1: the written name never walks the alias (it dies at a need), the direct spelling still meets it.
namespace legacy { namespace a { inline int ga() { return 0; } } inline int k(); }                       // stays
namespace legacy { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } } // moves
namespace legacy { inline int k() { return a::gm(); } }                                                  // stays
int main() { return legacy::k(); }
