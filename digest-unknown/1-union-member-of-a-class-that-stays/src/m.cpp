namespace lib { struct S { union { int i; long l; }; }; }
namespace legacy { int g() { return 0; } }
int main() { lib::S s; s.i = 4; return s.i; }
