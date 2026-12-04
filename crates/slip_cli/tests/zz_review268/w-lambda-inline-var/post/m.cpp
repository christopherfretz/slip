namespace acme { inline auto lam = [] { return 1; }; }
int u() { return acme::lam(); }
