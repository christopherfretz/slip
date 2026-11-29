namespace acme {

} namespace legacy { 
template <class T> struct P { T v; };
} namespace acme { 

template <class T> int ft(T) { return 0; }

} namespace legacy { 
extern "C++" {
template struct P<int>;
int g();
}
struct Z { int v; };
} namespace acme { 

}
