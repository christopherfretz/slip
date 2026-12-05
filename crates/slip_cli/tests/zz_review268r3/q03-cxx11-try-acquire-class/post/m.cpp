namespace acme { struct [[clang::try_acquire_capability(true)]] S { int x; }; }
int u() { acme::S s{1}; return s.x; }
