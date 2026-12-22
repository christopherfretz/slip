//! WP-549. Identical matcher inputs for the Kiln record and migration checks.
pub const HEADER: &str = "namespace std { struct string {}; }
namespace legacy {
template<class T> struct Expected { T value; Expected(T x) : value(x) {} };
namespace detail {
template<class T> inline int TakeExpected(Expected<T>& x) {return 4;}
template<class T> inline int TakeExpected(Expected<T>&& x) {return 8;}
inline int TakeError(int x) {return x;}
} }
using namespace legacy;
void observe(const char *);
struct AssertionResult { operator bool() const; const char *failure_message() const; };
struct Message {};
struct AssertHelper { AssertHelper(int, const char*, int, const char*); void operator=(const Message&) const; };
struct Matcher {};
Matcher Succeeded();
template<class M> struct PredicateFormatterFromMatcher {
  template<class T> AssertionResult operator()(const char* value_text, const T& x) const;
};
template<class M> PredicateFormatterFromMatcher<M> MakePredicateFormatterFromMatcher(M matcher);
#define FAIL_HELPER AssertHelper(1, __FILE__, __LINE__, gtest_ar.failure_message()) = Message()
#define EVAL(expression, fail) switch(0) case 0: default: if (const AssertionResult gtest_ar = (expression)) ; else fail
#define GTEST_IMPL(pred, v, fail) EVAL(pred(#v, v), fail)
#define PRED(pred, v) GTEST_IMPL(pred, v, FAIL_HELPER)
#define EXPECT_THAT(v, m) PRED(MakePredicateFormatterFromMatcher(m), v)
#define ASSERT_THAT(v, m) GTEST_IMPL(MakePredicateFormatterFromMatcher(m), v, return FAIL_HELPER)
#define EXPECT_THAT_EXPECTED(x, m) EXPECT_THAT(legacy::detail::TakeExpected(x), m)
#define ASSERT_THAT_EXPECTED(x, m) ASSERT_THAT(legacy::detail::TakeExpected(x), m)
#define EXPECT_THAT_ERROR(x, m) EXPECT_THAT(legacy::detail::TakeError(x), m)
#define ASSERT_THAT_ERROR(x, m) ASSERT_THAT(legacy::detail::TakeError(x), m)
#define EXPECT_NONFATAL_FAILURE(stmt, msg) do { if (true) { stmt; } observe(msg); } while (false)
";
pub const NESTED: &str = r#"struct Test { void body(); };
void Test::body() {
  EXPECT_NONFATAL_FAILURE(EXPECT_THAT_EXPECTED(Expected<int>(42), Succeeded()), "failed");
}
"#;
pub const BEFORE: &str = "void before() {
  auto parse = [] { return Expected<int>(1); };
  EXPECT_THAT_EXPECTED(parse(), Succeeded());
}
";
pub const AFTER: &str = "void after() {
  ASSERT_THAT_EXPECTED(Expected<int>(0), Succeeded());
  auto afterwards = [] { return 0; };
}
";
pub const PLAIN: &str = "void plain() {
  Expected<int> x(0);
  EXPECT_THAT_EXPECTED(x, Succeeded());
}
";
