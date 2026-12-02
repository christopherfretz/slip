namespace legacy { struct Box {}; inline int tuse(Box *) { return 0; } }
int u() { return legacy::tuse(nullptr); }
