namespace other { int o; }
namespace legacy {
static union { int kau; };
struct { int ksf; } kso;
namespace { union { int kau2; }; int kl; using namespace ::other; using ::other::o; }
struct KB { int b; };
struct KD : KB { using KB::b; };
enum class KE { ka, kb };
using enum KE;
template <class T> struct KS { template <class U> int mt() { return 0; } };
template struct KS<int>;
template int KS<int>::mt<int>();
extern "C" { int kc(); }
}
