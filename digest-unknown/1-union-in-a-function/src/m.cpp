namespace legacy { int g() { union { int i; long l; }; i = 4; return i; } }
int main() { return legacy::g(); }
