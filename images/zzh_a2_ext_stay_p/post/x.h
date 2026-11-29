namespace acme {

} namespace legacy { 
template <class T> struct P { T v; };
} namespace acme { 

template <class T> int ft(T) { return 0; }

} namespace legacy { 
extern "C++" {
extern template struct P<int>;
}
} namespace acme { 

struct Z { int v; };
}
