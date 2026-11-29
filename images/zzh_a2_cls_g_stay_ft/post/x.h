namespace acme {

} namespace legacy { 
template <class T> struct P { T v; };
template <class T> int ft(T) { return 0; }
extern "C++" {
template struct P<int>;
int g();
}
} namespace acme { 

struct Z { int v; };
}
