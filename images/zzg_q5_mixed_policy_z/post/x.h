#ifdef O
namespace other {
#endif
namespace acme {
struct Y { int v; };

} namespace legacy { 
int w();
struct Z { int v; };
} namespace acme { 

}
#ifdef O
}
#endif
