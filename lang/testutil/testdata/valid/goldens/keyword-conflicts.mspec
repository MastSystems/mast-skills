lang: mast/2
spec: api
title: REST API request lifecycle
status: active
version: 2

Targets
  $handler @file=src/api/handler.go#Handler
  $router @file=src/api/router.go#Route

Define
  status: the HTTP response status code returned to the client
  version: the API version extracted from the Accept header
  in: the deserialized request body after validation
  open: whether the connection remains open for keep-alive

Boundary
  in: HTTP request parsing and response serialization
  out: database queries and downstream service calls

Rule R1 [active $handler]
  Given a client sends a request with {version} in the Accept header
  Then route to the matching API version handler
    version: exactly one handler per API version
    status: 404 if no handler matches the requested version

Rule R2 [active $router]
  Given the handler produces a response and the connection is {open}
  Then serialize the response with the correct {status}
    status: must be a valid HTTP status code
    open: should we support streaming responses on open connections?

Rule R3 [active $handler]
  Given {in} fails schema validation
  Then reject with {status} 400 and include field-level errors
    count: exactly 1 error entry per invalid field
    format: JSON object with Boundary-like structure for nested errors
