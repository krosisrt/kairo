; Definitions only. Captures: @name, @definition.<kind>, optional @container.
; tree-sitter-bash has no tags query; this is ours.

(function_definition name: (word) @name) @definition.function

(program
  (variable_assignment name: (variable_name) @name) @definition.variable)
(program
  (declaration_command
    (variable_assignment name: (variable_name) @name)) @definition.variable)
