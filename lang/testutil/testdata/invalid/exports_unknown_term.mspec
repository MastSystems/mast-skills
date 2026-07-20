lang: mast/2
spec: eut
title: Exports unknown term
status: active
version: 1

Exports
  nonexistent_term

Define
  foo: a thing

Rule R1
  Given {foo} is present
  Then do something
