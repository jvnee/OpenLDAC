#include "bluetooth_timeout.h"

int main(void) {
    if (OpenLdacReadTimeout(0) != 0) return 1;
    if (OpenLdacReadTimeout(5) != -50000) return 2;
    if (OpenLdacReadTimeout(2000) != -20000000) return 3;
    if (OpenLdacReadTimeout(0xffffffffu) != -42949672950000LL) return 4;
    return 0;
}
