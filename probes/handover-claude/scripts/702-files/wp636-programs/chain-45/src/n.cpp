namespace legacy { int solo() { return 1; } struct Alone { int v; }; }
int n() { return legacy::solo() + legacy::Alone{2}.v; }
