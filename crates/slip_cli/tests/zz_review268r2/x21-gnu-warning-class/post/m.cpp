namespace acme { struct [[gnu::warning("w")]] S { int x; }; }
int u() { acme::S s{1}; return s.x; }
