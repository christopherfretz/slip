// The concept check asks a type for a member it does not have. The lookup finds
// nothing, and its row names no target.
template <class T> concept Has = requires { typename T::type; };
struct X {};
static_assert(!Has<X>);
int main() {}
