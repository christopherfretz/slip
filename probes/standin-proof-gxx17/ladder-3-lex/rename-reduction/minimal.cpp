namespace acme {}
namespace legacy { class Widget {}; }
template<class T> void f(int = 0);
template<> void f<int>(int);
template<class T> concept HasElement = requires { typename T::element_type; };
static_assert(!HasElement<legacy::Widget>);
