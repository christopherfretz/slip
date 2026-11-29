namespace acme {

} namespace legacy { 
extern "C" int cf();
} namespace acme { 

struct S { int v; int g() { return ::legacy::cf(); } };
struct Z { int v; };
}
