namespace legacy { int f(); int g(); }
namespace testing {
struct AssertionResult { bool ok; explicit AssertionResult(bool b) : ok(b) {} explicit operator bool() const { return ok; } };
struct Message { Message& operator<<(const char*) { return *this; } };
namespace internal {
struct AssertHelper { AssertHelper(const char*); void operator=(const Message&) const; };
const char* GetBoolAssertionFailureMessage(const AssertionResult&, const char*, const char*, const char*);
struct EqHelper { template <class A, class B> static AssertionResult Compare(const char*, const char*, const A& a, const B& b) { return AssertionResult(a == b); } };
}
}
#define GTEST_AMBIGUOUS_ELSE_BLOCKER_ switch (0) case 0: default:
#define GTEST_MESSAGE_(message) ::testing::internal::AssertHelper(message) = ::testing::Message()
#define GTEST_NONFATAL_FAILURE_(message) GTEST_MESSAGE_(message)
#define GTEST_TEST_BOOLEAN_(expression, text, actual, expected, fail) \
  GTEST_AMBIGUOUS_ELSE_BLOCKER_ \
  if (const ::testing::AssertionResult gtest_ar_ = ::testing::AssertionResult(expression)) \
    ; \
  else \
    fail(::testing::internal::GetBoolAssertionFailureMessage(gtest_ar_, text, #actual, #expected))
#define EXPECT_TRUE(condition) GTEST_TEST_BOOLEAN_(condition, "c", false, true, GTEST_NONFATAL_FAILURE_)
#define GTEST_ASSERT_(expression, on_failure) GTEST_AMBIGUOUS_ELSE_BLOCKER_ if (const ::testing::AssertionResult gtest_ar = (expression)) ; else on_failure("x")
#define GTEST_PRED_FORMAT2_(pred_format, v1, v2, on_failure) GTEST_ASSERT_(pred_format("a", "b", v1, v2), on_failure)
#define EXPECT_PRED_FORMAT2(pred_format, v1, v2) GTEST_PRED_FORMAT2_(pred_format, v1, v2, GTEST_NONFATAL_FAILURE_)
#define EXPECT_EQ(val1, val2) EXPECT_PRED_FORMAT2(::testing::internal::EqHelper::Compare, val1, val2)
void check() {
    EXPECT_EQ(legacy::f(), 1);
    EXPECT_TRUE(legacy::f()) << "msg";
}
