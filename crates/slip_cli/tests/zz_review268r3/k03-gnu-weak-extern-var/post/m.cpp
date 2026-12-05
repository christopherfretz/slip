namespace acme { [[gnu::weak]] extern int v; }
int u() { return acme::v; }
