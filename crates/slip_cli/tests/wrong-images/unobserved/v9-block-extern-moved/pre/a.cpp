namespace legacy { int s(); int g() { return s(); } }
int legacy::s() { return 0; }
