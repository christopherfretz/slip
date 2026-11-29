namespace acme {
struct Y { int v; };

} namespace legacy { 
int g2() { int hh(); return hh(); }
int hh() { return 3; }
} namespace acme { 

struct Z { int v; };
}
