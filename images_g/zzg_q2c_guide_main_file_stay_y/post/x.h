namespace acme {
template <class T> struct P { T v; P(T a, int) : v(a) {} };

} namespace legacy { 
struct Y { int v; };
int w();
} namespace acme { 

}
