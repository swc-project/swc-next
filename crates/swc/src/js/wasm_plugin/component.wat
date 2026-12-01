(component
  ;; The host replaces these three modules before compilation.
  (core module $provider)
  (core module $guest)
  (core module $storage)

  ;; The provider is instantiated first so the guest can import its AST API.
  ;; The guest allocator becomes callable after both instances are available.
  (core module $allocator
    (type $alloc (func (param i32 i32) (result i32)))
    (type $dealloc (func (param i32 i32 i32)))
    (type $realloc (func (param i32 i32 i32 i32) (result i32)))
    (import "storage" "allocators" (table 3 3 funcref))
    (func (export "alloc") (type $alloc)
      (call_indirect (type $alloc) (local.get 0) (local.get 1) (i32.const 0)))
    (func (export "dealloc") (type $dealloc)
      (call_indirect (type $dealloc) (local.get 0) (local.get 1) (local.get 2) (i32.const 1)))
    (func (export "realloc") (type $realloc)
      (call_indirect (type $realloc) (local.get 0) (local.get 1) (local.get 2) (local.get 3) (i32.const 2)))
  )
  (core module $register
    (import "storage" "allocators" (table 3 3 funcref))
    (import "guest" "swc_ast_guest_alloc" (func $alloc (param i32 i32) (result i32)))
    (import "guest" "swc_ast_guest_dealloc" (func $dealloc (param i32 i32 i32)))
    (import "guest" "swc_ast_guest_realloc" (func $realloc (param i32 i32 i32 i32) (result i32)))
    (elem (i32.const 0) func $alloc $dealloc $realloc)
  )

  (core module $transfer
    (import "ast" "memory" (memory 0))
    (import "ast" "swc_ast_allocate_result" (func $allocate (result i32)))
    (global $result (mut i32) (i32.const 0))
    (global $target (mut i32) (i32.const 0))
    (global $size (mut i32) (i32.const 0))

    (func $init
      (global.set $result (call $allocate)))
    (start $init)

    (func (export "view") (result i32)
      (local $pages i32)
      (i32.store (global.get $result) (i32.const 0))
      (local.set $pages (memory.size))
      (i32.store offset=4 (global.get $result)
        (select (i32.const -1) (i32.shl (local.get $pages) (i32.const 16))
          (i32.eq (local.get $pages) (i32.const 65536))))
      (global.get $result))

    (func (export "select") (param $ptr i32) (param $len i32)
      (global.set $target (local.get $ptr))
      (global.set $size (local.get $len)))

    ;; Canonical lowering writes the list directly into the selected AST table.
    (func (export "input-realloc") (param $old i32) (param $old-size i32)
        (param $align i32) (param $len i32) (result i32)
      (if (i32.or (local.get $old) (local.get $old-size)) (then unreachable))
      (if (i32.ne (local.get $align) (i32.const 1)) (then unreachable))
      (if (i32.ne (local.get $len) (global.get $size)) (then unreachable))
      (global.get $target))

    (func (export "write") (param $ptr i32) (param $len i32)
      (if (i32.ne (local.get $ptr) (global.get $target)) (then unreachable))
      (if (i32.ne (local.get $len) (global.get $size)) (then unreachable)))
  )

  (core instance $mem (instantiate $storage))
  (core instance $alloc (instantiate $allocator (with "storage" (instance $mem))))
  (core instance $ast (instantiate $provider
    (with "swc_ast_memory" (instance $mem))
    (with "swc_ast_allocator" (instance $alloc))))
  (core instance $plugin (instantiate $guest
    (with "swc_ast_v1" (instance $ast))
    (with "swc_ast_memory" (instance $mem))))
  (core instance $registered (instantiate $register
    (with "storage" (instance $mem))
    (with "guest" (instance $plugin))))
  (core instance $io (instantiate $transfer (with "ast" (instance $ast))))
  (alias core export $mem "memory" (core memory $memory))
  (alias core export $io "input-realloc" (core func $input-realloc))

  (func (export "abi") (result u64) (canon lift (core func $ast "swc_ast_abi")))
  (func (export "allocate-descriptor") (result u32)
    (canon lift (core func $ast "swc_ast_allocate_descriptor")))
  (func (export "reserve")
    (param "previous" u32) (param "descriptor" u32)
    (param "nodes" u32) (param "extra" u32) (param "source" u32)
    (param "strings" u32) (param "comments" u32) (result u32)
    (canon lift (core func $ast "swc_ast_reserve")))
  (func (export "begin") (param "reserved" u32) (param "root" u32) (param "flags" u32) (result u32)
    (canon lift (core func $ast "swc_ast_begin")))
  (func (export "transform") (param "handle" u32)
    (canon lift (core func $plugin "swc_ast_transform")))
  (func (export "describe") (param "handle" u32) (param "descriptor" u32)
    (canon lift (core func $ast "swc_ast_describe")))
  (func (export "view") (result (list u8))
    (canon lift (core func $io "view") (memory $memory)))
  (func (export "select") (param "ptr" u32) (param "len" u32)
    (canon lift (core func $io "select")))
  (func (export "write") (param "bytes" (list u8))
    (canon lift (core func $io "write") (memory $memory) (realloc $input-realloc)))
)
