cmake_minimum_required(VERSION 3.20)
project(neurus_qtnodes_smoke LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(QtNodes CONFIG REQUIRED)
add_executable(qtnodes_smoke main.cpp)
target_link_libraries(qtnodes_smoke PRIVATE QtNodes::QtNodes)
enable_testing()
add_test(NAME QtNodes.PrebuiltConsumer COMMAND qtnodes_smoke)
set_tests_properties(QtNodes.PrebuiltConsumer PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
