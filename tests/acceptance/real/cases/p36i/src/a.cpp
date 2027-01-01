// p36i: a using-directive in legacy::proj::mon, which stays (policy), names the moving legacy::proj::inst::lat
// relatively.
namespace legacy::proj::inst::lat { inline int k() { return 1; } }
namespace legacy::proj::mon {
using namespace inst::lat;
inline int u() { return k(); }
}  // namespace legacy::proj::mon
int main() { return legacy::proj::mon::u() == 1 ? 0 : 1; }
