(mtypes_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol march-types/1))
    (header_field
      (identifier spec)
      :
      (text_to_eol full-vocab))
    (header_field
      (identifier title)
      :
      (text_to_eol Full mtypes fixture with edge-type vocabulary))
    (header_field
      (identifier status)
      :
      (text_to_eol pending))
    (header_field
      (identifier version)
      :
      (text_to_eol 1))
    (header_field
      (identifier default-edge-type)
      :
      (text_to_eol Connects)))
  (edge_types_block
    EdgeTypes
    (edge_type_decl
      edge-type
      (identifier Connects)
      (edge_type_attr
        (identifier transport)
        :
        (text_to_eol tcp))
      (edge_type_attr
        (identifier direction)
        :
        (text_to_eol out)))
    (edge_type_decl
      edge-type
      (identifier Exposes)
      (edge_type_attr
        (identifier transport)
        :
        (text_to_eol in-process)))
    (edge_type_decl
      edge-type
      (identifier gRPC)
      (edge_type_attr
        (identifier transport)
        :
        (text_to_eol http2))
      (edge_type_attr
        (identifier protocol)
        :
        (text_to_eol grpc))))
  (component_types_block
    ComponentTypes
    (component_type_decl
      component-type
      (identifier service)
      (component_type_attr
        (identifier description)
        :
        (text_to_eol serves application requests)))
    (component_type_decl
      component-type
      (identifier gateway)
      (component_type_attr
        (identifier description)
        :
        (text_to_eol crosses a trust or network boundary)))))
