namespace acme {

} namespace legacy { 
template <class T> struct P { T v; };
} namespace acme { 

template <class T> int ft(T) { return 0; }
extern "C++" {
template int ft<int>(int);
}
struct Z { int v; };
}
