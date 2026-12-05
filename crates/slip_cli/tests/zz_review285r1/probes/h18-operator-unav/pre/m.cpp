namespace legacy { struct X {};  int operator+(X, X) { return 1; } }
int u() { return legacy::X() + legacy::X(); }
