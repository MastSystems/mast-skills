lang: mast/2
spec: example-constitution
title: Example constitution with a Tiers block
status: pending
version: 1
kind: constitution

Boundary
  in: rules in this spec
  out: enforcement machinery

Tiers
  baseline: R1, R2, R3
  advanced: R*

Rule R1 [pending]
  Given a request is received
  Then a response MUST be returned

Rule R2 [pending]
  Given a retry is triggered
  Then a backoff MUST be applied

Rule R3 [pending]
  Given an error occurs
  Then the error MUST be logged

Rule R4 [pending]
  Given a circuit breaker trips
  Then the service MUST shed load
