#pragma once
#include "gtest/gtest.h"
namespace legacy { struct Solver { explicit Solver(int n) : v(n) {} int v; }; }
namespace solver_test {
using namespace legacy;
template <typename T> class SolverTest : public ::testing::Test {
protected:
  T createSolver();
};
TYPED_TEST_SUITE_P(SolverTest);
TYPED_TEST_P(SolverTest, Var) { auto s = this->createSolver(); EXPECT_EQ(s.v, 10); }
REGISTER_TYPED_TEST_SUITE_P(SolverTest, Var);
}
