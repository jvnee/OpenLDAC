#include <stdint.h>
#include <limits.h>
typedef uintptr_t ULONG_PTR;
typedef int NTSTATUS;
#define STATUS_CANCELLED (-1)
#include "callback_route.h"
#include "open_child.h"

static void Receive(void *context, unsigned int code, void *parameters) {
    (void)parameters;
    *(unsigned int *)context += code;
}

typedef struct Fixture {
    int Cancelled;
    int Sent;
    int Drained;
    int SendFails;
    int CancelDuringSend;
    int CompleteInline;
    int Completed;
} Fixture;
static int Cancelled(void *opaque) { return ((Fixture *)opaque)->Cancelled; }
static int Send(void *opaque) {
    Fixture *fixture = opaque;
    fixture->Sent++;
    if (fixture->CancelDuringSend) fixture->Cancelled = 1;
    if (fixture->CompleteInline) fixture->Completed = 1;
    return !fixture->SendFails;
}
static int Wait(void *opaque) { return ((Fixture *)opaque)->Completed; }
static void Drain(void *opaque) {
    Fixture *fixture = opaque;
    fixture->Drained++;
    fixture->Completed = 1;
}
static NTSTATUS Status(void *opaque) {
    Fixture *fixture = opaque;
    if (!fixture->Completed && !fixture->SendFails) return -999;
    return fixture->SendFails ? -2 : fixture->Cancelled ? STATUS_CANCELLED : 0;
}

int main(void) {
    OpenLdacRoutes routes = {0};
    OpenLdacRoute first = {0}, second = {0};
    unsigned int received = 0;
    if (!BindRoute(&routes, &first, Receive, &received)) return 1;
    ULONG_PTR stale = first.Cookie;
    DispatchRoute(&routes, stale, 2, 0);
    if (received != 2) return 2;
    DetachRoute(&routes, &first);
    DetachRoute(&routes, &first);
    if (!BindRoute(&routes, &second, Receive, &received)) return 3;
    DispatchRoute(&routes, stale, 100, 0);
    if (received != 2 || second.Cookie == stale) return 4;
    DispatchRoute(&routes, second.Cookie, 3, 0);
    if (received != 5) return 5;
    DetachRoute(&routes, &second);
    routes.LastCookie = UINTPTR_MAX;
    if (BindRoute(&routes, &first, Receive, &received)) return 6;
    const OpenLdacChildIo io = {Cancelled, Send, Wait, Drain, Status};
    Fixture fixture = {.Cancelled = 1};
    if (RunOpenChild(&io, &fixture) != STATUS_CANCELLED || fixture.Sent) return 7;
    fixture = (Fixture){.SendFails = 1};
    if (RunOpenChild(&io, &fixture) != -2 || fixture.Drained) return 8;
    fixture = (Fixture){.CancelDuringSend = 1};
    if (RunOpenChild(&io, &fixture) != STATUS_CANCELLED || fixture.Drained != 1) return 9;
    fixture = (Fixture){.CompleteInline = 1};
    if (RunOpenChild(&io, &fixture) != 0 || fixture.Drained) return 10;
    fixture = (Fixture){0};
    if (RunOpenChild(&io, &fixture) != 0 || fixture.Drained != 1) return 11;
    return 0;
}
