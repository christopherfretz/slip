namespace acme {
template <class T> struct P { T v; };

} namespace legacy { 
template <class T> int ft(T) { return 0; }
} namespace acme { 

extern "C++" {
template struct P<int>;
}
struct Z { int v; };
}
