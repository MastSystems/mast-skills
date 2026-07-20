(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol cache))
    (header_field
      (identifier title)
      :
      (text_to_eol Least recently used cache with bounded capacity))
    (header_field
      (identifier status)
      :
      (text_to_eol amended))
    (header_field
      (identifier version)
      :
      (text_to_eol 4)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier cache_impl)
      (file_ref @file=src/cache/lru.go#LRUCache)))
  (exports_block
    Exports
    (identifier cache)
    (identifier entry))
  (define_block
    Define
    (define_entry
      (identifier cache)
      :
      (text_to_eol the LRU cache instance))
    (define_entry
      (identifier entry)
      :
      (text_to_eol a key-value pair stored in the cache))
    (define_entry
      (identifier capacity)
      :
      (text_to_eol the maximum number of entries the cache holds))
    (define_entry
      (identifier eviction)
      :
      (text_to_eol removal of the least recently used entry when at capacity)))
  (invariant_decl
    Invariant
    (invariant_id I1)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (placeholder
        {
        (name cache)
        })
      (text size never exceeds)
      (placeholder
        {
        (name capacity)
        })))
  (invariant_decl
    Invariant
    (invariant_id I2)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text every)
      (placeholder
        {
        (name entry)
        })
      (text has a unique key within the)
      (placeholder
        {
        (name cache)
        })))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status amended)
        $
        (identifier cache_impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name cache)
          })
        (text receives a get request for an existing)
        (placeholder
          {
          (name entry)
          })))
    (then_clause
      Then
      (rule_text
        (text return the value and mark the)
        (placeholder
          {
          (name entry)
          })
        (text as most recently used))
      (constraint
        (normative MUST)
        (identifier timing)
        :
        (text_to_eol O(1) average time))
      (constraint
        (normative MAY)
        (identifier concurrency)
        :
        (text_to_eol safe for concurrent readers))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status amended)
        $
        (identifier cache_impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name cache)
          })
        (text receives a get request for a missing key)))
    (then_clause
      Then
      (rule_text
        (text return a miss indicator without modifying)
        (placeholder
          {
          (name cache)
          })
        (text state))
      (constraint
        (normative MUST)
        (identifier timing)
        :
        (text_to_eol O(1) average time))
      (constraint
        (identifier concurrency)
        :
        (text_to_eol safe for concurrent readers))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status amended)
        $
        (identifier cache_impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name cache)
          })
        (text receives a put request and is below)
        (placeholder
          {
          (name capacity)
          })))
    (when_clause
      When
      (rule_text
        (text the key does not already exist in)
        (placeholder
          {
          (name cache)
          })))
    (then_clause
      Then
      (rule_text
        (text insert the)
        (placeholder
          {
          (name entry)
          })
        (text as most recently used))
      (constraint
        (normative SHOULD)
        (identifier count)
        :
        (text_to_eol cache size increases by 1))
      (constraint
        (normative MUST)
        (identifier concurrency)
        :
        (text_to_eol exclusive write lock required))))
  (rule
    (rule_header
      Rule
      (rule_id R4)
      (status_chip
        [
        (rule_status amended)
        $
        (identifier cache_impl)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name cache)
          })
        (text receives a put request and is at)
        (placeholder
          {
          (name capacity)
          })))
    (then_clause
      Then
      (rule_text
        (text perform)
        (placeholder
          {
          (name eviction)
          })
        (text and insert the new)
        (placeholder
          {
          (name entry)
          }))
      (constraint
        (normative MUST)
        (identifier count)
        :
        (text_to_eol cache size remains at capacity))
      (constraint
        (normative MUST)
        (identifier ordering)
        :
        (text_to_eol evict the least recently used entry))
      (constraint
        (normative SHOULD)
        (identifier concurrency)
        :
        (text_to_eol exclusive write lock required))
      (constraint
        (normative MAY)
        (identifier timing)
        :
        (text_to_eol O(1) average time including eviction)))))
