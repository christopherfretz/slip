namespace legacy { static union { int i; }; int g() { i = 4; return i; } }
int main() { return legacy::g(); }
