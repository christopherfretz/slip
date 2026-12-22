namespace other { struct Tag {}; }
namespace legacy {
struct Tag {};
struct Receiver {};
int choose(int);
template<class T> void by_ptr(void (*)(legacy::Tag, decltype(choose(T{}))));
template<class T> void by_ref(void (&)(legacy::Tag, decltype(choose(T{}))));
template<class T> void by_member(void (Receiver::*)(legacy::Tag, decltype(choose(T{}))));
template<class T> void nested(void (*)(void (*)(legacy::Tag, decltype(choose(T{})))));
template<class T, class P = void (*)(legacy::Tag, decltype(choose(T{})))> struct Class {};
template<class T, class P = void (*)(legacy::Tag, decltype(choose(T{})))> void fun();
template<class T, class P = void (*)(legacy::Tag, decltype(choose(T{})))> using Alias = P;
template<class T, class P = void (*)(legacy::Tag, decltype(choose(T{})))> inline P var = {};
struct Member { template<class T> void method(void (*)(legacy::Tag, decltype(choose(T{})))); };
struct Host { template<class T> friend void buddy(void (*)(legacy::Tag, decltype(choose(T{})))) {} };
}
