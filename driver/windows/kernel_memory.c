#include <ntddk.h>

// The WDK static memset has MSVC-linker-specific function override metadata.
// Use the x64 intrinsic so LLD does not pull that object into a kernel image.
void * __cdecl memset(void *destination, int value, size_t count) {
    __stosb((unsigned char *)destination, (unsigned char)value, count);
    return destination;
}
