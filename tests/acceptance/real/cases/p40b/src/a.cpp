// p40b: control: p40 without the policy (nothing stays).
namespace legacy::proj::store { inline int k() { return 1; } }
namespace legacy::proj::user {
using namespace legacy::proj::store;
inline int u() { return k(); }
}  // namespace legacy::proj::user
int main() { return legacy::proj::user::u() == 1 ? 0 : 1; }
