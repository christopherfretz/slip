namespace acme { [[gnu::abi_tag("t")]] int a() { return 1; } }
int u() { return acme::a(); }
