namespace legacy { namespace q { namespace det { inline int v = 2; } } }   // dependency: stays
namespace legacy {                                                          // owned: moves
inline int v = 1;
namespace q { namespace r { using namespace ::legacy::q::det; inline int g() { return v; } } }
}
int main() { return legacy::q::r::g(); }
