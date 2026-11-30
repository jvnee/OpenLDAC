#pragma once
#include <ntddk.h>
#include <wdf.h>

typedef struct OpenLdacOperation {
    KEVENT Cancel;
} OpenLdacOperation;
WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(OpenLdacOperation, OpenLdacGetOperation);

NTSTATUS OpenLdacBeginOpen(WDFREQUEST request);
BOOLEAN OpenLdacEndOpen(WDFREQUEST request);
NTSTATUS OpenLdacWaitOpen(WDFREQUEST request, KEVENT *event);
NTSTATUS OpenLdacSubmitOpen(WDFIOTARGET target, WDFREQUEST parent, void *brb, ULONG size);
