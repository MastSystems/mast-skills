lang: mast/2
spec: weasel
title: Spec with weasel words everywhere
status: active
version: 1

Define
  fuzzy_count: approximately 3 items should be enough

Rule R1
  Given a request is received
  Then probably retry the operation
    count: roughly 3 times
