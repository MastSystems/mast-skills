lang: mast/2
spec: kafka
title: Apache Kafka distributed event log
status: active
version: 3
extends: pub-sub >= 1

References
  $protocol @file=docs/protocol.md
  $replication @file=docs/replication.md#ISR

Targets
  $broker @file=src/broker/broker.go#Broker
  $consumer @file=src/consumer/group.go#ConsumerGroup

Depends on
  pub-sub >= 1

Exports
  partition
  record
  offset
  consumer_group
  ISR
  high_water_mark
  transactional_ID

Define
  broker: a server node in the Kafka cluster that stores partitions and serves client requests
  topic: a named category to which records are published
  partition:
    | an ordered, immutable sequence of records within a topic
    | each identified by a sequential offset
  record:
    | a key-value pair with headers, timestamp, and offset
    | appended atomically to a partition log
  offset: a unique, monotonically increasing 64-bit integer assigned to each record in a partition
  segment: a contiguous chunk of the partition log stored as a pair of files on disk
  consumer_group:
    | a set of consumers that cooperatively consume partitions of one or more topics
    | using a group coordinator for assignment and rebalance
  ISR:
    | the in-sync replica set containing the leader and all followers
    | whose log end offset is within the replica lag threshold
  high_water_mark:
    | the offset up to which all ISR members have replicated
    | consumers may only read up to this offset
  log_end_offset: the offset of the next record to be written on a given replica
  leader_epoch: a monotonically increasing integer that changes each time a new leader is elected
  idempotent_producer:
    | a producer configured with enable.idempotence=true
    | guaranteeing exactly-once delivery per partition via sequence numbers
  transactional_ID:
    | a unique identifier for a transactional producer enabling atomic writes
    | across multiple partitions and consumer offset commits
  replication_factor: the total number of replicas for a partition including the leader
  log_compaction:
    | a background process that retains only the latest record for each key
    | removing obsolete records while preserving tombstones for a configurable period

Boundary
  in: produce -- records from producer clients
  in: group_coordinate -- JoinGroup, SyncGroup, and Heartbeat requests from consumer group members
  in: inter_broker_replicate -- Fetch requests from follower replicas replicating partition data from the leader
  in: admin -- topic creation, deletion, and configuration changes
  out: consume -- records delivered to consumer clients via the Fetch API
  out: group_coordinate -- partition assignments and rebalance notifications sent to consumer group members

Invariant I1 [active]
  records within a single {partition} are always delivered to consumers in offset order

Invariant I2 [active]
  every {record} in a {partition} has a unique, monotonically increasing {offset}

Invariant I3 [active]
  a {partition} has exactly one leader replica at any given time

Invariant I4 [active]
  the {high_water_mark} never exceeds the {log_end_offset} on any replica

Invariant I5 [active]
  the {ISR} for a {partition} always includes the leader

Invariant I6 [active]
  a committed {record} is never lost as long as at least one {ISR} member survives

Invariant I7 [active]
  when acks=all, a produce request is not acknowledged until all {ISR} members have written the {record} to their local log

Invariant I8 [active]
  an {idempotent_producer} guarantees that retried produce requests result in exactly one copy of each {record} in the log

Rule R1 [active $broker]
  Given a {partition} leader fails or becomes unreachable
  When the controller detects the failure via the session timeout
  Then elect a new leader from the {ISR}
    MUST consistency:
      | the new leader must have a {log_end_offset} at or above
      | the previous {high_water_mark}
    MUST NOT data_loss:
      | never elect a replica outside the {ISR} unless
      | unclean leader election is explicitly enabled
    SHOULD availability: complete leader election within one session timeout interval
    MAY optimization: prefer the replica with the highest {log_end_offset}

Rule R2 [active $consumer]
  Given a {consumer_group} member joins, leaves, or fails a heartbeat
  When the group coordinator triggers a rebalance
  Then reassign {partition} ownership among remaining members
    MUST assignment: every {partition} is assigned to exactly one member
    MUST NOT duplication:
      | no {partition} is assigned to more than one member
      | at the end of a rebalance
    SHOULD protocol: use cooperative rebalance to minimize stop-the-world pauses
    MAY stickiness: prefer to keep existing assignments unchanged

Rule R3 [active $broker]
  Given a producer sends a {record} with acks=all
  When the leader appends the {record} to its local log
  Then replicate to all {ISR} members before acknowledging
    MUST durability: do not acknowledge until all {ISR} members confirm
    MUST NOT premature_ack: never acknowledge before replication completes
    SHOULD NOT timeout_default: set a produce timeout shorter than the replica lag threshold
    MAY batching: accumulate multiple records into a single replicated batch

Rule R4 [active $broker]
  Given an {idempotent_producer} sends a {record} with a sequence number
  When the {broker} receives a duplicate sequence number for the same {partition}
  Then deduplicate and return success without appending a second copy
    MUST dedup: exactly one copy of each {record} per producer session
    MUST NOT reorder: reject out-of-order sequence numbers with an error

Rule R5 [amended $broker]
  Given a {transactional_ID} producer begins a transaction
  When the producer sends commit or abort to the transaction coordinator
  Then atomically apply or discard all records written in the transaction
    MUST atomicity: all records in the transaction are visible or none are
    MUST NOT partial_commit: never expose a subset of transactional records
    MAY performance: buffer transactional records in memory before commit
    open: exactly-once semantics across multiple topics

Rule R6 [active $broker]
  Given {log_compaction} runs on a {partition} with tombstone records
  When a key has multiple records in the log
  Then retain only the latest {record} for each key
    MUST retention: preserve the most recent {record} per key
    SHOULD NOT premature_delete:
      | do not remove tombstones before the configured
      | delete retention period expires
    MAY scheduling: run compaction during low-traffic periods
    open: ordering guarantees across partitions within the same topic

Rule R7 [new $broker]
  Given the KRaft controller quorum receives a leader resignation
  When a controller node has the most up-to-date metadata log
  Then elect that node as the new active controller
    MUST quorum: a majority of controller nodes must agree on the new leader
    MUST NOT split_brain: never allow two active controllers simultaneously
    SHOULD convergence: all brokers should apply the new metadata within one heartbeat interval
    MAY protocol: use Raft pre-vote to avoid disrupting stable leaders
