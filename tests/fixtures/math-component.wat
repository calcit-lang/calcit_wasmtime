;; Minimal pure WASI Component fixture for Calcit native `:tests` and Rust verification.
;; Exports:
;; - top-level `add-s32(a: s32, b: s32) -> s32`
;; - interface `demo:math/calc@0.1.0`:
;;   - `echo-string(s: string) -> string`
;;   - `sum-list(xs: list<s32>) -> s32`
;;   - `sum-point(p: record { x: s32, y: s32 }) -> s32`
(component
  (core module $m
    (memory (export "memory") 1)
    (global $bump (mut i32) (i32.const 1024))

    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $ptr i32)
      (local.set $ptr (global.get $bump))
      (global.set $bump (i32.add (local.get $ptr) (local.get 3)))
      (local.get $ptr))

    (func (export "add-s32") (param i32 i32) (result i32)
      (i32.add (local.get 0) (local.get 1)))

    (func (export "echo-slice") (param $ptr i32) (param $len i32) (result i32)
      (i32.store (i32.const 0) (local.get $ptr))
      (i32.store (i32.const 4) (local.get $len))
      (i32.const 0))

    (func (export "sum-list") (param $ptr i32) (param $len i32) (result i32)
      (local $idx i32)
      (local $acc i32)
      (block $done
        (loop $loop
          (br_if $done (i32.ge_u (local.get $idx) (local.get $len)))
          (local.set $acc
            (i32.add
              (local.get $acc)
              (i32.load (i32.add (local.get $ptr) (i32.mul (local.get $idx) (i32.const 4))))))
          (local.set $idx (i32.add (local.get $idx) (i32.const 1)))
          (br $loop)))
      (local.get $acc))

    (func (export "sum-point") (param $x i32) (param $y i32) (result i32)
      (i32.add (local.get $x) (local.get $y)))
  )

  (core instance $i (instantiate $m))
  (alias core export $i "memory" (core memory $mem))
  (alias core export $i "realloc" (core func $realloc))
  (type $point (record (field "x" s32) (field "y" s32)))

  (func (export "add-s32") (param "a" s32) (param "b" s32) (result s32)
    (canon lift (core func $i "add-s32")))

  (func $echo_string (param "s" string) (result string)
    (canon lift (core func $i "echo-slice") (memory $mem) (realloc $realloc)))
  (func $sum_list (param "xs" (list s32)) (result s32)
    (canon lift (core func $i "sum-list") (memory $mem) (realloc $realloc)))
  (func $sum_point (param "p" $point) (result s32)
    (canon lift (core func $i "sum-point")))

  (instance $calc
    (export "point" (type $point))
    (export "echo-string" (func $echo_string))
    (export "sum-list" (func $sum_list))
    (export "sum-point" (func $sum_point))
  )
  (export "demo:math/calc@0.1.0" (instance $calc))
)
