
namespace lit {
unsigned long long operator""_km(unsigned long long v) { return v * 1000; }
}
using namespace lit;
unsigned long long f() {
    return 42_km;
}
