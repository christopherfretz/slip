#pragma once
// Like a test framework's throw assertion: on failure, one literal holds both the stringized statement and the
// stringized exception type, passed on as a run-time string.
namespace legacy::vend { struct Missing {}; }
inline void report(const char*) {}
#define CHECK_THROWS_AS(stmt, exc) \
    do { bool caught = false; try { stmt; } catch (exc const&) { caught = true; } \
         if (!caught) { report("Expected: " #stmt " throws an exception of type " #exc "."); } } while (false)
