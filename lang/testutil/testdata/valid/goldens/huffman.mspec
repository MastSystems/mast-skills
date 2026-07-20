lang: mast/2
spec: huffman
title: Huffman encoding and decoding
status: active
version: 2

References
  $freq_table @file=src/encoding/frequency.go#FrequencyTable
  $bitstream @file=src/encoding/bitstream.go#BitStream

Targets
  $encoder @file=src/encoding/huffman.go#Encode
  $tree_builder @file=src/encoding/tree.go#BuildTree

Depends on
  io >= 1

Define
  frequency_table: a table mapping each symbol to its occurrence count
  tree: a binary tree where leaves represent symbols and paths represent codes
  code_table: a mapping from each symbol to its variable-length bit string
  symbol: a byte value appearing in the input stream
  prefix_property: no code is a prefix of any other code
  encoded_output: the compressed bitstream produced by encoding
  decoded_output: the original byte sequence reconstructed from the bitstream
  eof_marker: a special symbol appended to signal end of encoded data

Boundary
  in: byte streams and symbol frequency analysis
  out: file I/O and stream transport

Rule R1 [active $encoder]
  Given input bytes are provided for encoding
  Then build a {frequency_table} and construct the Huffman {tree}
    ordering: lower frequency nodes are combined first
    tie-breaking: left child has lower frequency

Rule R2 [active $tree_builder]
  Given {tree} is constructed
  Then derive the {code_table} preserving the {prefix_property}
    uniqueness: every {symbol} maps to exactly one code
    optimality: more frequent symbols get shorter codes

Rule R3 [active $encoder]
  Given {encoded_output} and the {tree} are provided for decoding
  Then produce {decoded_output} matching the original input byte-for-byte
    correctness: round-trip encode then decode yields identical bytes
    termination: stop at {eof_marker}
