namespace legacy { namespace a { inline int ga() { return 0; } } }
namespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; }
namespace M2 = legacy::L;
int u() { return M2::ga() + M2::gm(); }
