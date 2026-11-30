namespace acme { int g() { return 1; } int y() { return 2; } }
int u() { return acme::g() + acme::y(); }
