namespace acme {
template <class T> struct P { T v; };
template <class T> int ft(T) { return 0; }
extern "C++" {
template int ft<int>(int);
}

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
