# Stopping a streamed Windows panel run

Can the panel interrupt a child that is waiting for the model without claiming an action was rolled back? Microsoft's [TerminateProcess reference](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-terminateprocess) documents asynchronous termination of another process: wait for termination before reporting it. The existing [Ctrl+C ADR](../adr/0020-ctrl-c-cancellation.md) deliberately waits until an engine boundary and cannot interrupt a blocking model call.

The panel worker retains the child handle and polls for process exit or a Stop request while a separate reader drains the existing progress stream. A Stop before launch takes no action; termination after launch is indeterminate because a prior action could already have changed the app. A child that exits before the Stop takes effect keeps its normal verified outcome. Per-run button IDs keep a delayed click from stopping a later run. This does not roll back actions or close the target application.

An alternative was to signal engine cancellation via stdin and allow a grace period. That could preserve a trace on clean cancellation but would leave the user waiting at a blocking call and require a new CLI control channel. Killing only after stdout closes would offer no cancellation at all while the model is blocked.
