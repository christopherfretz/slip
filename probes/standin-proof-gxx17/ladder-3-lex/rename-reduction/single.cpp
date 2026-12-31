namespace acme {}
namespace legacy { class Widget {}; }
template<class T> concept HasElement = requires { typename T::element_type; };
static_assert(!HasElement<legacy::Widget>);
template<class T> int read(T t) { return t.Widget; }
