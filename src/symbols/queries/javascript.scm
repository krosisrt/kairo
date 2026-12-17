; Definitions only. Captures: @name, @definition.<kind>, optional @container.
; Derived from tree-sitter-javascript's tags.scm.

(method_definition
  name: [(property_identifier) (private_property_identifier)] @name) @definition.method

[
  (class name: (_) @name)
  (class_declaration name: (_) @name)
] @definition.class

[
  (function_expression name: (identifier) @name)
  (function_declaration name: (identifier) @name)
  (generator_function name: (identifier) @name)
  (generator_function_declaration name: (identifier) @name)
] @definition.function

(variable_declarator
  name: (identifier) @name
  value: [(arrow_function) (function_expression) (generator_function)]) @definition.function

(assignment_expression
  left: [
    (identifier) @name
    (member_expression property: (property_identifier) @name)
  ]
  right: [(arrow_function) (function_expression)]) @definition.function

(pair
  key: (property_identifier) @name
  value: [(arrow_function) (function_expression)]) @definition.function

(field_definition
  property: [(property_identifier) (private_property_identifier)] @name) @definition.property

(program
  (lexical_declaration
    (variable_declarator name: (identifier) @name) @definition.variable))

(program
  (export_statement
    (lexical_declaration
      (variable_declarator name: (identifier) @name) @definition.variable)))
