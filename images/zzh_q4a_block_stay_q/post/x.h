namespace acme {
struct A { int v; };

} namespace legacy { 
extern "C++" {
struct Y { int v; };
struct Q { int v; };
}
} namespace acme { 

struct Z { int v; };
}
