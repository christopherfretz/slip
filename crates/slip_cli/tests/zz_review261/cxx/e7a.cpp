namespace legacy __attribute__((visibility("default"))) { int und(); extern int ev; }
int u() { return legacy::und() + legacy::ev; }
