int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
inline int di = 0;
inline decltype(di) dj = 0;

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
