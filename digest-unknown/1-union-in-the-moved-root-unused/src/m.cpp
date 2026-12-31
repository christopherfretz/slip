namespace legacy { static union { int i; }; int g() { return 4; } }
int main() { return legacy::g(); }
