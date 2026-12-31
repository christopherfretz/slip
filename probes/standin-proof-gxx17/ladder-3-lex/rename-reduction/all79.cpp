#include <format>
#include <vector>
#include <deque>
#include <optional>
namespace acme {}
namespace legacy { class Widget {}; }
template<class T> void f(int = 0);
template<> void f<legacy::Widget>(int);
#define ORD(T) bool operator==(const T&) const; bool operator<(const T&) const; \
  bool operator>(const T&) const; bool operator<=(const T&) const; bool operator>=(const T&) const
namespace llvm {
class MachineBasicBlock;
struct DbgVariableFragmentInfo {};
bool operator==(const DbgVariableFragmentInfo&, const DbgVariableFragmentInfo&);
bool operator<(const DbgVariableFragmentInfo&, const DbgVariableFragmentInfo&);
namespace remarks {
struct Argument {};
struct RemarkLocation {};
bool operator==(const RemarkLocation&, const RemarkLocation&);
bool operator<(const RemarkLocation&, const RemarkLocation&);
template<class T> bool operator<(const std::optional<T>&, const std::optional<T>&);
}
class StringRef { public: ORD(StringRef); };
template<class T, unsigned N> struct SmallVector { ORD(SmallVector); };
}
namespace clang {
class ValueDecl;
class SourceLocation {};
struct CharUnits { ORD(CharUnits); };
}
using V = std::vector<llvm::MachineBasicBlock *>;
using D = std::deque<std::pair<clang::ValueDecl *, clang::SourceLocation>>;
static_assert(std::random_access_iterator<V::iterator>);
static_assert(std::random_access_iterator<V::const_iterator>);
static_assert(std::random_access_iterator<D::iterator>);
static_assert(!std::__detail::__iter_with_nested_types<unsigned long>);
static_assert(!std::__detail::__cpp17_iterator<unsigned long>);
static_assert(!std::three_way_comparable<llvm::StringRef>);
static_assert(!std::three_way_comparable<clang::CharUnits>);
static_assert(!std::three_way_comparable<llvm::SmallVector<llvm::remarks::Argument, 5>>);
static_assert(!std::__detail::__partially_ordered_with<llvm::DbgVariableFragmentInfo, llvm::DbgVariableFragmentInfo>);
static_assert(!std::__detail::__partially_ordered_with<llvm::remarks::RemarkLocation, llvm::remarks::RemarkLocation>);
using L = std::optional<llvm::remarks::RemarkLocation>;
using M = std::optional<llvm::DbgVariableFragmentInfo>;
static_assert(!std::__detail::__partially_ordered_with<L, L>);
static_assert(!std::__detail::__partially_ordered_with<M, M>);
