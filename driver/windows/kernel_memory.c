#include <ntddk.h>

// The WDK static memset has MSVC-linker-specific function override metadata.
// Volatile stores prevent the compiler from replacing this implementation
// with another call to memset.
void * __cdecl memset(void *destination, int value, size_t count) {
    volatile unsigned char *bytes = (volatile unsigned char *)destination;
    while (count != 0) {
        *bytes++ = (unsigned char)value;
        --count;
    }
    return destination;
}
