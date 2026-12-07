cmake_minimum_required(VERSION 3.27)
project(NeurusGlslLangSmoke LANGUAGES CXX)

if(NOT NEURUS_GLSL_PREFIX)
	message(FATAL_ERROR "Pass the installed package with -DNEURUS_GLSL_PREFIX=...")
endif()
add_library(neurus_glsl_lang STATIC IMPORTED)
if(WIN32)
	set(archive "${NEURUS_GLSL_PREFIX}/lib/neurus_glsl_lang.lib")
	set_property(TARGET neurus_glsl_lang PROPERTY INTERFACE_LINK_LIBRARIES
		userenv ws2_32 bcrypt ntdll advapi32 synchronization)
else()
	set(archive "${NEURUS_GLSL_PREFIX}/lib/libneurus_glsl_lang.a")
	find_package(Threads REQUIRED)
	set_property(TARGET neurus_glsl_lang PROPERTY INTERFACE_LINK_LIBRARIES
		Threads::Threads ${CMAKE_DL_LIBS} m)
endif()
set_target_properties(neurus_glsl_lang PROPERTIES
	IMPORTED_LOCATION "${archive}"
	INTERFACE_INCLUDE_DIRECTORIES "${NEURUS_GLSL_PREFIX}/include")
add_executable(glsl_lang_smoke main.cpp)
target_compile_features(glsl_lang_smoke PRIVATE cxx_std_20)
target_link_libraries(glsl_lang_smoke PRIVATE neurus_glsl_lang)
enable_testing()
add_test(NAME glsl_lang_c_abi COMMAND glsl_lang_smoke)
