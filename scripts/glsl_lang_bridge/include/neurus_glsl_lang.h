#pragma once

#ifdef __cplusplus
extern "C" {
#endif

// Returns an owned UTF-8 JSON response. Release it with neurus_glsl_free.
char* neurus_glsl_request(const char* input);
void neurus_glsl_free(char* value);

#ifdef __cplusplus
}
#endif
