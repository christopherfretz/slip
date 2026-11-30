namespace acme { int g(); }
namespace acme { int y(); int b1(); }
namespace modern { int z(); }
int user() { return acme::g() + acme::y() + modern::z() + acme::b1(); }
