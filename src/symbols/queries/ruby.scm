; Definitions only. Captures: @name, @definition.<kind>, optional @container.
; Derived from tree-sitter-ruby's tags.scm.

(method name: (_) @name) @definition.method
(singleton_method name: (_) @name) @definition.method
(alias name: (_) @name) @definition.method

(class
  name: [
    (constant) @name
    (scope_resolution name: (_) @name)
  ]) @definition.class

(module
  name: [
    (constant) @name
    (scope_resolution name: (_) @name)
  ]) @definition.module

(assignment left: (constant) @name) @definition.constant
