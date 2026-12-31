namespace legacy { static union { int i; }; int g() { return i; } }
int main() { legacy::i = 4; return legacy::g(); }
