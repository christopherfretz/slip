namespace acme { struct Opaque; }
int g() { acme::Opaque *p = nullptr; return p ? 0 : 9; }
