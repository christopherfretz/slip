namespace legacy {
extern "C" int cf();
struct S { int v; int g() { return cf(); } };
struct Z { int v; };
}
