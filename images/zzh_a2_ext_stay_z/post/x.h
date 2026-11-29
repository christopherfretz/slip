namespace acme {
template <class T> struct P { T v; };
template <class T> int ft(T) { return 0; }
extern "C++" {
extern template struct P<int>;
}

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
