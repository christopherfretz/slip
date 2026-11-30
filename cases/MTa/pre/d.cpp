namespace legacy { int g(); }
namespace acme { int y(); int z(); int b1(); }
int user() { return legacy::g() + acme::y() + acme::z() + acme::b1(); }
