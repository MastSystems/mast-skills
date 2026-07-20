(march_file
  (header
    (header_field
      (identifier lang)
      :
      (text_to_eol march/1))
    (header_field
      (identifier spec)
      :
      (text_to_eol full-domain))
    (header_field
      (identifier title)
      :
      (text_to_eol Full march fixture with components and edges))
    (header_field
      (identifier status)
      :
      (text_to_eol pending))
    (header_field
      (identifier version)
      :
      (text_to_eol 1)))
  (uses_statement
    uses
    {
    (uses_entry
      (identifier component)
      :
      (identifier Receipts))
    (uses_entry
      (identifier edge-type)
      :
      (identifier Connects))
    }
    from
    (identifier billing))
  (component_decl
    (component_kind component)
    (identifier Frontend)
    (port_attr
      port
      :
      (text_to_eol http))
    (port_attr
      port
      :
      (text_to_eol metrics))
    (expose_attr
      expose
      :
      (text_to_eol api.public)))
  (component_decl
    (component_kind service)
    (identifier UserService)
    (port_attr
      port
      :
      (text_to_eol http))
    (expose_attr
      expose
      :
      (text_to_eol users.list)))
  (component_decl
    (component_kind component)
    (identifier AdminService)
    extends
    (identifier UserService)
    (port_attr
      port
      :
      (text_to_eol http)))
  (component_decl
    (component_kind gateway)
    (identifier Gateway)
    extends
    (identifier Frontend)
    (port_attr
      port
      :
      (text_to_eol ingress))
    (expose_attr
      expose
      :
      (text_to_eol gateway.public))
    (composes_attr
      composes
      :
      (identifier Frontend)
      (identifier UserService)))
  (edges_block
    Edges
    (edge_line
      edge
      (identifier e1)
      :
      (identifier Frontend)
      (arrow_form
        -
        [
        (identifier Connects)
        ]
        ->)
      (identifier UserService)
      (file_ref @file=cli/src/lib.rs#run))
    (edge_line
      edge
      (identifier e2)
      :
      (identifier UserService)
      (arrow_form
        -
        [
        ]
        ->)
      (identifier AdminService)
      (edge_note
        note
        :
        (text_to_eol implemented at runtime by a downstream worker, no in-tree call site)))
    (edge_line
      edge
      (identifier e3)
      :
      (identifier Gateway)
      (arrow_form
        -
        [
        (identifier Connects)
        ]
        ->)
      (identifier Frontend)
      (file_ref @file=cli/src/lib.rs#dispatch))))
