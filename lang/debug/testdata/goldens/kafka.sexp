(spec_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol mast/2))
    (header_field
      (identifier spec)
      :
      (text_to_eol kafka))
    (header_field
      (identifier title)
      :
      (text_to_eol Apache Kafka distributed event log))
    (header_field
      (identifier status)
      :
      (text_to_eol active))
    (header_field
      (identifier version)
      :
      (text_to_eol 3))
    (header_field
      (identifier extends)
      :
      (text_to_eol pub-sub >= 1)))
  (references_block
    References
    (ref_entry
      $
      (identifier protocol)
      (file_ref @file=docs/protocol.md))
    (ref_entry
      $
      (identifier replication)
      (file_ref @file=docs/replication.md#ISR)))
  (targets_block
    Targets
    (ref_entry
      $
      (identifier broker)
      (file_ref @file=src/broker/broker.go#Broker))
    (ref_entry
      $
      (identifier consumer)
      (file_ref @file=src/consumer/group.go#ConsumerGroup)))
  (depends_block
    Depends
    on
    (dependency
      (identifier pub-sub)
      (version_constraint
        >=
        (integer 1))))
  (exports_block
    Exports
    (identifier partition)
    (identifier record)
    (identifier offset)
    (identifier consumer_group)
    (identifier ISR)
    (identifier high_water_mark)
    (identifier transactional_ID))
  (define_block
    Define
    (define_entry
      (identifier broker)
      :
      (text_to_eol a server node in the Kafka cluster that stores partitions and serves client requests))
    (define_entry
      (identifier topic)
      :
      (text_to_eol a named category to which records are published))
    (define_entry
      (identifier partition)
      :
      (text_to_eol an ordered, immutable sequence of records within a topic
each identified by a sequential offset))
    (define_entry
      (identifier record)
      :
      (text_to_eol a key-value pair with headers, timestamp, and offset
appended atomically to a partition log))
    (define_entry
      (identifier offset)
      :
      (text_to_eol a unique, monotonically increasing 64-bit integer assigned to each record in a partition))
    (define_entry
      (identifier segment)
      :
      (text_to_eol a contiguous chunk of the partition log stored as a pair of files on disk))
    (define_entry
      (identifier consumer_group)
      :
      (text_to_eol a set of consumers that cooperatively consume partitions of one or more topics
using a group coordinator for assignment and rebalance))
    (define_entry
      (identifier ISR)
      :
      (text_to_eol the in-sync replica set containing the leader and all followers
whose log end offset is within the replica lag threshold))
    (define_entry
      (identifier high_water_mark)
      :
      (text_to_eol the offset up to which all ISR members have replicated
consumers may only read up to this offset))
    (define_entry
      (identifier log_end_offset)
      :
      (text_to_eol the offset of the next record to be written on a given replica))
    (define_entry
      (identifier leader_epoch)
      :
      (text_to_eol a monotonically increasing integer that changes each time a new leader is elected))
    (define_entry
      (identifier idempotent_producer)
      :
      (text_to_eol a producer configured with enable.idempotence=true
guaranteeing exactly-once delivery per partition via sequence numbers))
    (define_entry
      (identifier transactional_ID)
      :
      (text_to_eol a unique identifier for a transactional producer enabling atomic writes
across multiple partitions and consumer offset commits))
    (define_entry
      (identifier replication_factor)
      :
      (text_to_eol the total number of replicas for a partition including the leader))
    (define_entry
      (identifier log_compaction)
      :
      (text_to_eol a background process that retains only the latest record for each key
removing obsolete records while preserving tombstones for a configurable period)))
  (boundary_block
    Boundary
    (boundary_entry
      (identifier in)
      :
      (text_to_eol produce -- records from producer clients))
    (boundary_entry
      (identifier in)
      :
      (text_to_eol group_coordinate -- JoinGroup, SyncGroup, and Heartbeat requests from consumer group members))
    (boundary_entry
      (identifier in)
      :
      (text_to_eol inter_broker_replicate -- Fetch requests from follower replicas replicating partition data from the leader))
    (boundary_entry
      (identifier in)
      :
      (text_to_eol admin -- topic creation, deletion, and configuration changes))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol consume -- records delivered to consumer clients via the Fetch API))
    (boundary_entry
      (identifier out)
      :
      (text_to_eol group_coordinate -- partition assignments and rebalance notifications sent to consumer group members)))
  (invariant_decl
    Invariant
    (invariant_id I1)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text records within a single)
      (placeholder
        {
        (name partition)
        })
      (text are always delivered to consumers in offset order)))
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
        (name record)
        })
      (text in a)
      (placeholder
        {
        (name partition)
        })
      (text has a unique, monotonically increasing)
      (placeholder
        {
        (name offset)
        })))
  (invariant_decl
    Invariant
    (invariant_id I3)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text a)
      (placeholder
        {
        (name partition)
        })
      (text has exactly one leader replica at any given time)))
  (invariant_decl
    Invariant
    (invariant_id I4)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text the)
      (placeholder
        {
        (name high_water_mark)
        })
      (text never exceeds the)
      (placeholder
        {
        (name log_end_offset)
        })
      (text on any replica)))
  (invariant_decl
    Invariant
    (invariant_id I5)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text the)
      (placeholder
        {
        (name ISR)
        })
      (text for a)
      (placeholder
        {
        (name partition)
        })
      (text always includes the leader)))
  (invariant_decl
    Invariant
    (invariant_id I6)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text a committed)
      (placeholder
        {
        (name record)
        })
      (text is never lost as long as at least one)
      (placeholder
        {
        (name ISR)
        })
      (text member survives)))
  (invariant_decl
    Invariant
    (invariant_id I7)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text when acks=all, a produce request is not acknowledged until all)
      (placeholder
        {
        (name ISR)
        })
      (text members have written the)
      (placeholder
        {
        (name record)
        })
      (text to their local log)))
  (invariant_decl
    Invariant
    (invariant_id I8)
    (status_chip
      [
      (invariant_status active)
      ])
    (rule_text
      (text an)
      (placeholder
        {
        (name idempotent_producer)
        })
      (text guarantees that retried produce requests result in exactly one copy of each)
      (placeholder
        {
        (name record)
        })
      (text in the log)))
  (rule
    (rule_header
      Rule
      (rule_id R1)
      (status_chip
        [
        (rule_status active)
        $
        (identifier broker)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name partition)
          })
        (text leader fails or becomes unreachable)))
    (when_clause
      When
      (rule_text
        (text the controller detects the failure via the session timeout)))
    (then_clause
      Then
      (rule_text
        (text elect a new leader from the)
        (placeholder
          {
          (name ISR)
          }))
      (constraint
        (normative MUST)
        (identifier consistency)
        :
        (pipe_block
          | the new leader must have a {log_end_offset} at or above
          | the previous {high_water_mark}))
      (constraint
        (normative MUST NOT)
        (identifier data_loss)
        :
        (pipe_block
          | never elect a replica outside the {ISR} unless
          | unclean leader election is explicitly enabled))
      (constraint
        (normative SHOULD)
        (identifier availability)
        :
        (text_to_eol complete leader election within one session timeout interval))
      (constraint
        (normative MAY)
        (identifier optimization)
        :
        (text_to_eol prefer the replica with the highest {log_end_offset}))))
  (rule
    (rule_header
      Rule
      (rule_id R2)
      (status_chip
        [
        (rule_status active)
        $
        (identifier consumer)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name consumer_group)
          })
        (text member joins, leaves, or fails a heartbeat)))
    (when_clause
      When
      (rule_text
        (text the group coordinator triggers a rebalance)))
    (then_clause
      Then
      (rule_text
        (text reassign)
        (placeholder
          {
          (name partition)
          })
        (text ownership among remaining members))
      (constraint
        (normative MUST)
        (identifier assignment)
        :
        (text_to_eol every {partition} is assigned to exactly one member))
      (constraint
        (normative MUST NOT)
        (identifier duplication)
        :
        (pipe_block
          | no {partition} is assigned to more than one member
          | at the end of a rebalance))
      (constraint
        (normative SHOULD)
        (identifier protocol)
        :
        (text_to_eol use cooperative rebalance to minimize stop-the-world pauses))
      (constraint
        (normative MAY)
        (identifier stickiness)
        :
        (text_to_eol prefer to keep existing assignments unchanged))))
  (rule
    (rule_header
      Rule
      (rule_id R3)
      (status_chip
        [
        (rule_status active)
        $
        (identifier broker)
        ]))
    (given_clause
      Given
      (rule_text
        (text a producer sends a)
        (placeholder
          {
          (name record)
          })
        (text with acks=all)))
    (when_clause
      When
      (rule_text
        (text the leader appends the)
        (placeholder
          {
          (name record)
          })
        (text to its local log)))
    (then_clause
      Then
      (rule_text
        (text replicate to all)
        (placeholder
          {
          (name ISR)
          })
        (text members before acknowledging))
      (constraint
        (normative MUST)
        (identifier durability)
        :
        (text_to_eol do not acknowledge until all {ISR} members confirm))
      (constraint
        (normative MUST NOT)
        (identifier premature_ack)
        :
        (text_to_eol never acknowledge before replication completes))
      (constraint
        (normative SHOULD NOT)
        (identifier timeout_default)
        :
        (text_to_eol set a produce timeout shorter than the replica lag threshold))
      (constraint
        (normative MAY)
        (identifier batching)
        :
        (text_to_eol accumulate multiple records into a single replicated batch))))
  (rule
    (rule_header
      Rule
      (rule_id R4)
      (status_chip
        [
        (rule_status active)
        $
        (identifier broker)
        ]))
    (given_clause
      Given
      (rule_text
        (text an)
        (placeholder
          {
          (name idempotent_producer)
          })
        (text sends a)
        (placeholder
          {
          (name record)
          })
        (text with a sequence number)))
    (when_clause
      When
      (rule_text
        (text the)
        (placeholder
          {
          (name broker)
          })
        (text receives a duplicate sequence number for the same)
        (placeholder
          {
          (name partition)
          })))
    (then_clause
      Then
      (rule_text
        (text deduplicate and return success without appending a second copy))
      (constraint
        (normative MUST)
        (identifier dedup)
        :
        (text_to_eol exactly one copy of each {record} per producer session))
      (constraint
        (normative MUST NOT)
        (identifier reorder)
        :
        (text_to_eol reject out-of-order sequence numbers with an error))))
  (rule
    (rule_header
      Rule
      (rule_id R5)
      (status_chip
        [
        (rule_status amended)
        $
        (identifier broker)
        ]))
    (given_clause
      Given
      (rule_text
        (text a)
        (placeholder
          {
          (name transactional_ID)
          })
        (text producer begins a transaction)))
    (when_clause
      When
      (rule_text
        (text the producer sends commit or abort to the transaction coordinator)))
    (then_clause
      Then
      (rule_text
        (text atomically apply or discard all records written in the transaction))
      (constraint
        (normative MUST)
        (identifier atomicity)
        :
        (text_to_eol all records in the transaction are visible or none are))
      (constraint
        (normative MUST NOT)
        (identifier partial_commit)
        :
        (text_to_eol never expose a subset of transactional records))
      (constraint
        (normative MAY)
        (identifier performance)
        :
        (text_to_eol buffer transactional records in memory before commit))
      (open_marker
        open
        :
        (text_to_eol exactly-once semantics across multiple topics))))
  (rule
    (rule_header
      Rule
      (rule_id R6)
      (status_chip
        [
        (rule_status active)
        $
        (identifier broker)
        ]))
    (given_clause
      Given
      (rule_text
        (placeholder
          {
          (name log_compaction)
          })
        (text runs on a)
        (placeholder
          {
          (name partition)
          })
        (text with tombstone records)))
    (when_clause
      When
      (rule_text
        (text a key has multiple records in the log)))
    (then_clause
      Then
      (rule_text
        (text retain only the latest)
        (placeholder
          {
          (name record)
          })
        (text for each key))
      (constraint
        (normative MUST)
        (identifier retention)
        :
        (text_to_eol preserve the most recent {record} per key))
      (constraint
        (normative SHOULD NOT)
        (identifier premature_delete)
        :
        (pipe_block
          | do not remove tombstones before the configured
          | delete retention period expires))
      (constraint
        (normative MAY)
        (identifier scheduling)
        :
        (text_to_eol run compaction during low-traffic periods))
      (open_marker
        open
        :
        (text_to_eol ordering guarantees across partitions within the same topic))))
  (rule
    (rule_header
      Rule
      (rule_id R7)
      (status_chip
        [
        (rule_status new)
        $
        (identifier broker)
        ]))
    (given_clause
      Given
      (rule_text
        (text the KRaft controller quorum receives a leader resignation)))
    (when_clause
      When
      (rule_text
        (text a controller node has the most up-to-date metadata log)))
    (then_clause
      Then
      (rule_text
        (text elect that node as the new active controller))
      (constraint
        (normative MUST)
        (identifier quorum)
        :
        (text_to_eol a majority of controller nodes must agree on the new leader))
      (constraint
        (normative MUST NOT)
        (identifier split_brain)
        :
        (text_to_eol never allow two active controllers simultaneously))
      (constraint
        (normative SHOULD)
        (identifier convergence)
        :
        (text_to_eol all brokers should apply the new metadata within one heartbeat interval))
      (constraint
        (normative MAY)
        (identifier protocol)
        :
        (text_to_eol use Raft pre-vote to avoid disrupting stable leaders)))))
