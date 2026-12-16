#include <string.h>
int denoise(int w, int h, const float* in, const void* a, const void* b, float* out, const char* mode) { (void)a; (void)b; (void)mode; memcpy(out, in, (size_t)w * (size_t)h * 3 * sizeof(float)); return 1; }
