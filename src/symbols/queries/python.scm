; Definitions only. Captures: @name, @definition.<kind>, optional @container.
; Derived from tree-sitter-python's tags.scm.

(class_definition
  name: (identifier) @name) @definition.class

(function_definition
  name: (identifier) @name) @definition.function

(module
  (expression_statement
    (assignment left: (identifier) @name) @definition.variable))
