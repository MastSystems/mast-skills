lang: mast/2
spec: dri
title: Duplicate rule ID
status: active
version: 1

Define
  foo: a thing

Rule R1
  Given {foo} is present
  Then do something

Rule R1
  Given {foo} is absent
  Then do something else
