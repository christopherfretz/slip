namespace legacy {
namespace cl {
int before() { return 0; }
template<class T> struct Box { T value; };
extern template class Box<int>;
int after() { return 0; }
int sibling() { return 0; }
}
int unrelated() { return 0; }
}
