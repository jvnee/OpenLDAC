#pragma once

// BthPort forwards the BRB value to KeSetTimer on the tested Windows build.
// Use a relative interval so the request cannot expire against the UTC epoch.
static inline long long OpenLdacReadTimeout(unsigned int milliseconds) {
    return -(long long)milliseconds * 10000;
}
