lang: mast/2
spec: rl
title: Token bucket rate limiter
status: active
version: 1

Targets
  $impl @file=main.go

Define
  bucket: a counter of available tokens, replenished at a fixed rate
  request: an incoming API call that consumes one token
  refill_interval: the time period between token replenishments

Invariant I1 [active]
  {bucket} token count is never negative

Invariant I2 [active]
  {bucket} token count never exceeds the configured maximum

Rule R1 [active $impl]
  Given {bucket} has at least 1 token and a {request} arrives
  When the {request} passes authentication
  Then allow the {request} and decrement {bucket} by 1
    MUST count: exactly 1 token consumed per request
    SHOULD timing:
      | check-and-decrement is atomic using compare-and-swap
      | on the token counter

Rule R2 [active $impl]
  Given {bucket} has 0 tokens and a {request} arrives
  Then reject the {request} with HTTP 429
    MUST timing: response within 5ms
    count: 0 tokens consumed
    MAY retry: include Retry-After header with {refill_interval}
