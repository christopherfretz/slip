cmake_minimum_required(VERSION 3.20)
project(fx283r C CXX)
add_executable(fx a.cpp b.c)
# The environment every build rule runs in, as make gives it.
add_custom_target(envdump ALL COMMAND env -0 > ${CMAKE_BINARY_DIR}/rule-env.bin VERBATIM)
