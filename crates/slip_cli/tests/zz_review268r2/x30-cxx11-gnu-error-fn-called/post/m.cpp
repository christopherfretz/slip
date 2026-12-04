namespace acme { [[gnu::error("boom")]] int a(); }
int u() { return acme::a(); }
