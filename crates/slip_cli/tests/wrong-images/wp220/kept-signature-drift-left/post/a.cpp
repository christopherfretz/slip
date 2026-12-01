namespace acme { struct Box {}; }
namespace legacy { inline int tuse(acme::Box *) { return 0; } }
int u() { return legacy::tuse(nullptr); }
