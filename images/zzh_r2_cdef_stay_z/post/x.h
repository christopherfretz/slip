namespace acme {

} namespace legacy { 
extern "C" int cf();
} namespace acme { 

struct S { int v; int g() { return cf(); } };

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
