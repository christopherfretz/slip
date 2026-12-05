namespace acme { struct [[clang::unavailable]] S { int x; }; }
int u() { acme::S s{1}; return s.x; }
