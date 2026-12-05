namespace acme { struct Box {}; inline int tuse(Box *) { return 0; } }
int u() { return acme::tuse(nullptr); }
