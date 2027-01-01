#include "res.h"
#include "base.h"
namespace legacy::test {
template <> Solver SolverTest<Solver>::createSolver() { return Solver(10); }
namespace {
INSTANTIATE_TYPED_TEST_SUITE_P(MySolverTest, SolverTest, Solver, );
}
}
