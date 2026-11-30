#include "avdtp_transport.h"
#include "open_child.h"

static EVT_WDF_REQUEST_CANCEL CancelOpen;

static void CancelOpen(WDFREQUEST request) {
    // Hand completion to the dispatch thread. Signalling is the last access
    // through request, including when UnmarkCancelable reports STATUS_CANCELLED.
    KeSetEvent(&OpenLdacGetOperation(request)->Cancel, IO_NO_INCREMENT, FALSE);
}

NTSTATUS OpenLdacBeginOpen(WDFREQUEST request) {
    KeInitializeEvent(&OpenLdacGetOperation(request)->Cancel, NotificationEvent, FALSE);
    return WdfRequestMarkCancelableEx(request, CancelOpen);
}

BOOLEAN OpenLdacEndOpen(WDFREQUEST request) {
    if (WdfRequestUnmarkCancelable(request) != STATUS_CANCELLED) return FALSE;
    KeWaitForSingleObject(&OpenLdacGetOperation(request)->Cancel, Executive, KernelMode, FALSE, NULL);
    return TRUE;
}

NTSTATUS OpenLdacWaitOpen(WDFREQUEST request, KEVENT *event) {
    void *objects[] = {&OpenLdacGetOperation(request)->Cancel, event};
    NTSTATUS wait = KeWaitForMultipleObjects(2, objects, WaitAny, Executive, KernelMode, FALSE, NULL, NULL);
    return wait == STATUS_WAIT_1 ? STATUS_SUCCESS : STATUS_CANCELLED;
}

typedef struct OpenChild {
    WDFREQUEST Request;
    WDFIOTARGET Target;
    KEVENT *Cancel;
    KEVENT Done;
} OpenChild;

static EVT_WDF_REQUEST_COMPLETION_ROUTINE ChildComplete;
static void ChildComplete(WDFREQUEST request, WDFIOTARGET target,
                          PWDF_REQUEST_COMPLETION_PARAMS result, WDFCONTEXT opaque) {
    UNREFERENCED_PARAMETER(request);
    UNREFERENCED_PARAMETER(target);
    UNREFERENCED_PARAMETER(result);
    OpenChild *child = opaque;
    KeSetEvent(&child->Done, IO_NO_INCREMENT, FALSE);
}

static int ChildCancelled(void *opaque) {
    return KeReadStateEvent(((OpenChild *)opaque)->Cancel) != 0;
}
static int SendChild(void *opaque) {
    OpenChild *child = opaque;
    return WdfRequestSend(child->Request, child->Target, NULL);
}
static int WaitChild(void *opaque) {
    OpenChild *child = opaque;
    void *objects[] = {&child->Done, child->Cancel};
    LARGE_INTEGER timeout;
    timeout.QuadPart = WDF_REL_TIMEOUT_IN_MS(10000);
    return KeWaitForMultipleObjects(2, objects, WaitAny, Executive, KernelMode, FALSE, &timeout, NULL)
        == STATUS_WAIT_0;
}
static void CancelAndDrainChild(void *opaque) {
    OpenChild *child = opaque;
    WdfRequestCancelSentRequest(child->Request);
    KeWaitForSingleObject(&child->Done, Executive, KernelMode, FALSE, NULL);
}
static NTSTATUS ChildStatus(void *opaque) {
    return WdfRequestGetStatus(((OpenChild *)opaque)->Request);
}

NTSTATUS OpenLdacSubmitOpen(WDFIOTARGET target, WDFREQUEST parent, void *brb, ULONG size) {
    OpenChild child = {0};
    child.Cancel = &OpenLdacGetOperation(parent)->Cancel;
    child.Target = target;
    KeInitializeEvent(&child.Done, NotificationEvent, FALSE);

    NTSTATUS status = WdfRequestCreate(WDF_NO_OBJECT_ATTRIBUTES, target, &child.Request);
    if (!NT_SUCCESS(status)) return status;
    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT(&attributes);
    attributes.ParentObject = child.Request;
    WDFMEMORY memory;
    status = WdfMemoryCreatePreallocated(&attributes, brb, size, &memory);
    if (NT_SUCCESS(status)) status = WdfIoTargetFormatRequestForInternalIoctlOthers(
        target, child.Request, IOCTL_INTERNAL_BTH_SUBMIT_BRB, memory, NULL, NULL, NULL, NULL, NULL);
    if (NT_SUCCESS(status)) {
        static const OpenLdacChildIo io = {ChildCancelled, SendChild, WaitChild, CancelAndDrainChild, ChildStatus};
        WdfRequestSetCompletionRoutine(child.Request, ChildComplete, &child);
        status = RunOpenChild(&io, &child);
    }
    WdfObjectDelete(child.Request);
    return status;
}
