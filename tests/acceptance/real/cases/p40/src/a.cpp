// p40: a using-directive in legacy::proj::user names legacy::proj::store, whose only function stays (policy);
// legacy::proj::user has a function of its own.
namespace legacy::proj::store { inline int k() { return 1; } }
namespace legacy::proj::user {
using namespace legacy::proj::store;
inline int u() { return k(); }
}  // namespace legacy::proj::user
int main() { return legacy::proj::user::u() == 1 ? 0 : 1; }
