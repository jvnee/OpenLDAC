#pragma once

// The submitting thread owns the lower request through completion. The cancel callback
// only signals an event. Cancellation during Send (including inline completion)
// therefore never races deletion of the lower request or its BRB.
typedef struct OpenLdacChildIo {
    int (*Cancelled)(void *);
    int (*Send)(void *);
    int (*Wait)(void *); // true on completion, false on cancellation or timeout
    void (*CancelAndDrain)(void *);
    NTSTATUS (*Status)(void *);
} OpenLdacChildIo;

static inline NTSTATUS RunOpenChild(const OpenLdacChildIo *io, void *child) {
    if (io->Cancelled(child)) return STATUS_CANCELLED;
    if (io->Send(child) && !io->Wait(child)) io->CancelAndDrain(child);
    return io->Status(child);
}
