
namespace bb { struct B {}; }
namespace on {
struct Outer : bb::B { struct Inner; template <class T> struct M {}; };
struct Outer::Inner : Outer {};
}
on::Outer::Inner iv;
on::Outer::M<on::Outer> mo;
on::Outer::M<int> mi;
