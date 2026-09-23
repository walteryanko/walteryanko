# YCS Conductor

Engineering case study prepared on 2026-09-23 and updated for public publication. Private product implementations remain private; the selected technical excerpts have separate public repositories and licenses.

## PROBLEM

Coordinate AI-related operations without hiding uncertain outcomes, duplicate costs or missing approvals.

## CONSTRAINTS

Provider acceptance and transport success are different facts. Approval, scope and estimated cost must remain bound to the same proposal. Production integrations and strategic routing rules remain private.

## ARCHITECTURE

A proposal enters an approval state, reserves a budget, passes through a provider interface and emits audit events. Ambiguous outcomes enter UNKNOWN and keep their reservation until reconciliation.

## DECISIONS

Publish a fresh offline reference implementation after inspecting the production design. Retry only confirmed nonacceptance with known zero cost. Keep delivery handlers outside state transitions.

## IMPLEMENTATION

Conductor Lite includes a state machine, proposal fingerprints, a cost ledger, pull-driven Event Bus, mock providers and evidence-bound reconciliation. No production module is copied.

## TESTING

14 local tests passed during preparation: approval/scope binding, concurrency within a process, idempotency conflicts, UNKNOWN, budget retention, retry bounds, invalid costs, overruns and event delivery behavior.

## RESULT

An executable reference demonstrates a synthetic ambiguous result and later reconciliation. The reference source is public under MIT; it is not a production service.

## KNOWN LIMITATIONS

No authenticated users, durable database, transactional outbox or distributed exactly-once claim. Evidence is provided by a trusted host. Retry timing/backoff and crash recovery are outside this excerpt.

## LESSONS

UNKNOWN is an operational state, not a reason to immediately retry. Observed and reserved costs must stay distinguishable.

## PUBLIC EVIDENCE

[Source, tests and CLI demo](https://github.com/walteryanko/ycs-conductor-lite) · [CI runs](https://github.com/walteryanko/ycs-conductor-lite/actions). Repository license: MIT, within its documented scope.

© 2026 Walter Yanko / Yanko Creative Studio. All Rights Reserved. This case-study text does not override the separate licenses of the public code repositories.
