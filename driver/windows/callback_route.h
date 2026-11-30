#pragma once

// BthPort retains the WDM ReferenceObject while it can call the driver. Pass a
// value cookie, never a WDF-context address, across that lifetime boundary.
// All list operations, including dispatch, run under the single registry lock.
typedef void (*OpenLdacRoutedCallback)(void *, unsigned int, void *);

typedef struct OpenLdacRoute {
    struct OpenLdacRoute *Next;
    ULONG_PTR Cookie;
    OpenLdacRoutedCallback Callback;
    void *Context;
} OpenLdacRoute;

typedef struct OpenLdacRoutes {
    OpenLdacRoute *First;
    ULONG_PTR LastCookie;
} OpenLdacRoutes;

static inline int BindRoute(OpenLdacRoutes *routes, OpenLdacRoute *route,
                            OpenLdacRoutedCallback callback, void *context) {
    if (route->Cookie || routes->LastCookie == ~(ULONG_PTR)0) return 0;
    route->Cookie = ++routes->LastCookie;
    route->Callback = callback;
    route->Context = context;
    route->Next = routes->First;
    routes->First = route;
    return 1;
}

static inline void DispatchRoute(OpenLdacRoutes *routes, ULONG_PTR cookie, unsigned int code, void *parameters) {
    for (OpenLdacRoute *route = routes->First; route; route = route->Next) {
        if (route->Cookie == cookie) {
            route->Callback(route->Context, code, parameters);
            return;
        }
    }
}

static inline void DetachRoute(OpenLdacRoutes *routes, OpenLdacRoute *route) {
    if (!route->Cookie) return;
    OpenLdacRoute **link = &routes->First;
    while (*link && *link != route) link = &(*link)->Next;
    if (*link) *link = route->Next;
    *route = (OpenLdacRoute){0};
}
