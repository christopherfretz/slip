namespace legacy { namespace q { namespace det { inline int v = 2; } } }
namespace acme {
inline int v = 1;
namespace q { namespace r { using namespace ::legacy::q::det; inline int g() { return legacy::q::det::v; } } }
}
int main() { return acme::q::r::g(); }
