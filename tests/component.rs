use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use calcit_wasmtime::call_component;
use cirru_edn::{Edn, EdnListView, EdnTag};

struct TempWasm {
  path: PathBuf,
}

impl TempWasm {
  fn from_wat(tag: &str, wat_src: &str) -> Self {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("calcit_wasmtime_{tag}_{pid}_{id}.wasm"));
    let bytes = wat::parse_str(wat_src).expect("valid WAT/component-WAT fixture");
    std::fs::write(&path, bytes).expect("write temp wasm file");
    Self { path }
  }

  fn path_str(&self) -> String {
    self.path.to_string_lossy().into_owned()
  }
}

impl Drop for TempWasm {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.path);
  }
}

/// Component with top-level numeric, bool, and option exports.
const TOP_LEVEL_COMPONENT_WAT: &str = r#"
(component
  (core module $m
    (func (export "add-s32") (param i32 i32) (result i32)
      local.get 0
      local.get 1
      i32.add)
    (func (export "add-s64") (param i64 i64) (result i64)
      local.get 0
      local.get 1
      i64.add)
    (func (export "mul-f64") (param f64 f64) (result f64)
      local.get 0
      local.get 1
      f64.mul)
    (func (export "invert") (param i32) (result i32)
      local.get 0
      i32.eqz)
    (func (export "unwrap-or-ten") (param i32 i32) (result i32)
      local.get 0
      if (result i32)
        local.get 1
      else
        i32.const 10
      end)
    (memory (export "memory") 1)
    (func (export "maybe-positive") (param i32) (result i32)
      local.get 0
      i32.const 0
      i32.gt_s
      if
        i32.const 0
        i32.const 1
        i32.store
        i32.const 4
        local.get 0
        i32.store
      else
        i32.const 0
        i32.const 0
        i32.store
      end
      i32.const 0)
  )
  (core instance $i (instantiate $m))
  (alias core export $i "memory" (core memory $mem))
  (func (export "add-s32") (param "a" s32) (param "b" s32) (result s32)
    (canon lift (core func $i "add-s32")))
  (func (export "add-s64") (param "a" s64) (param "b" s64) (result s64)
    (canon lift (core func $i "add-s64")))
  (func (export "mul-f64") (param "a" f64) (param "b" f64) (result f64)
    (canon lift (core func $i "mul-f64")))
  (func (export "invert") (param "v" bool) (result bool)
    (canon lift (core func $i "invert")))
  (func (export "unwrap-or-ten") (param "v" (option s32)) (result s32)
    (canon lift (core func $i "unwrap-or-ten")))
  (func (export "maybe-positive") (param "v" s32) (result (option s32))
    (canon lift (core func $i "maybe-positive") (memory $mem)))
)
"#;

/// Component exporting a versioned WIT interface `demo:math/calc@0.1.0`
/// with string, list<s32>, list<u8> (buffer), and record { x: s32, y: s32 } functions.
const INTERFACE_COMPONENT_WAT: &str = r#"
(component
  (core module $m
    (memory (export "memory") 1)
    (global $bump (mut i32) (i32.const 1024))

    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $ptr i32)
      (local.set $ptr (global.get $bump))
      (global.set $bump (i32.add (local.get $ptr) (local.get 3)))
      (local.get $ptr))

    ;; echo-string / echo-bytes: returns (ptr, len) stored at fixed retptr 0
    (func (export "echo-slice") (param $ptr i32) (param $len i32) (result i32)
      (i32.store (i32.const 0) (local.get $ptr))
      (i32.store (i32.const 4) (local.get $len))
      (i32.const 0))

    ;; sum-list(ptr, len) -> s32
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

    ;; sum-point(x, y) -> x + y
    (func (export "sum-point") (param $x i32) (param $y i32) (result i32)
      (i32.add (local.get $x) (local.get $y)))

    ;; make-point(x, y) -> retptr holding { x: i32, y: i32 }
    (func (export "make-point") (param $x i32) (param $y i32) (result i32)
      (i32.store (i32.const 16) (local.get $x))
      (i32.store (i32.const 20) (local.get $y))
      (i32.const 16))
  )

  (core instance $i (instantiate $m))
  (alias core export $i "memory" (core memory $mem))
  (alias core export $i "realloc" (core func $realloc))
  (type $point (record (field "x" s32) (field "y" s32)))

  (func $echo_string (param "s" string) (result string)
    (canon lift (core func $i "echo-slice") (memory $mem) (realloc $realloc)))
  (func $echo_bytes (param "b" (list u8)) (result (list u8))
    (canon lift (core func $i "echo-slice") (memory $mem) (realloc $realloc)))
  (func $sum_list (param "xs" (list s32)) (result s32)
    (canon lift (core func $i "sum-list") (memory $mem) (realloc $realloc)))
  (func $sum_point (param "p" $point) (result s32)
    (canon lift (core func $i "sum-point")))
  (func $make_point (param "x" s32) (param "y" s32) (result $point)
    (canon lift (core func $i "make-point") (memory $mem)))

  (instance $calc
    (export "point" (type $point))
    (export "echo-string" (func $echo_string))
    (export "echo-bytes" (func $echo_bytes))
    (export "sum-list" (func $sum_list))
    (export "sum-point" (func $sum_point))
    (export "make-point" (func $make_point))
  )
  (export "demo:math/calc@0.1.0" (instance $calc))
)
"#;

#[test]
fn top_level_numeric_bool_and_option_calls() {
  let wasm = TempWasm::from_wat("top_level", TOP_LEVEL_COMPONENT_WAT);
  let p = wasm.path_str();

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("add-s32"),
    Edn::List(EdnListView(vec![Edn::Number(19.0), Edn::Number(23.0)])),
  ])
  .expect("add-s32");
  assert_eq!(res, Edn::Number(42.0));

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::Nil,
    Edn::str("add-s64"),
    Edn::List(EdnListView(vec![Edn::Number(1_000_000_000.0), Edn::Number(234.0)])),
  ])
  .expect("add-s64");
  assert_eq!(res, Edn::Number(1_000_000_234.0));

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("mul-f64"),
    Edn::List(EdnListView(vec![Edn::Number(2.5), Edn::Number(4.0)])),
  ])
  .expect("mul-f64");
  assert_eq!(res, Edn::Number(10.0));

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("invert"),
    Edn::List(EdnListView(vec![Edn::Bool(true)])),
  ])
  .expect("invert");
  assert_eq!(res, Edn::Bool(false));

  // Option::None via Nil
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("unwrap-or-ten"),
    Edn::List(EdnListView(vec![Edn::Nil])),
  ])
  .expect("option none");
  assert_eq!(res, Edn::Number(10.0));

  // Option::Some via direct value and (:some v)
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("unwrap-or-ten"),
    Edn::List(EdnListView(vec![Edn::Number(99.0)])),
  ])
  .expect("option direct");
  assert_eq!(res, Edn::Number(99.0));

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("unwrap-or-ten"),
    Edn::List(EdnListView(vec![Edn::enum_value("some", vec![Edn::Number(77.0)])])),
  ])
  .expect("option enum");
  assert_eq!(res, Edn::Number(77.0));

  // Returned Option::Some and Option::None marshal to Calcit Option enum values
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("maybe-positive"),
    Edn::List(EdnListView(vec![Edn::Number(42.0)])),
  ])
  .expect("return option some");
  assert_eq!(res, Edn::enum_value("some", vec![Edn::Number(42.0)]));

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("maybe-positive"),
    Edn::List(EdnListView(vec![Edn::Number(-1.0)])),
  ])
  .expect("return option none");
  assert_eq!(res, Edn::enum_value("none", vec![]));
}

#[test]
fn interface_string_list_buffer_and_record_calls() {
  let wasm = TempWasm::from_wat("iface", INTERFACE_COMPONENT_WAT);
  let p = wasm.path_str();
  let iface = "demo:math/calc@0.1.0";

  // String round-trip
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(iface),
    Edn::str("echo-string"),
    Edn::List(EdnListView(vec![Edn::str("hello calcit component!")])),
  ])
  .expect("echo-string");
  assert_eq!(res, Edn::str("hello calcit component!"));

  // Buffer <-> list<u8> round-trip
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(iface),
    Edn::str("echo-bytes"),
    Edn::List(EdnListView(vec![Edn::Buffer(vec![1, 2, 3, 255])])),
  ])
  .expect("echo-bytes");
  assert_eq!(res, Edn::Buffer(vec![1, 2, 3, 255]));

  // List<s32>
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(iface),
    Edn::str("sum-list"),
    Edn::List(EdnListView(vec![Edn::List(EdnListView(vec![
      Edn::Number(10.0),
      Edn::Number(20.0),
      Edn::Number(12.0),
    ]))])),
  ])
  .expect("sum-list");
  assert_eq!(res, Edn::Number(42.0));

  // Record from Map
  let map = Edn::map_from_iter([(Edn::tag("x"), Edn::Number(15.0)), (Edn::tag("y"), Edn::Number(27.0))]);
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(iface),
    Edn::str("sum-point"),
    Edn::List(EdnListView(vec![map])),
  ])
  .expect("sum-point map");
  assert_eq!(res, Edn::Number(42.0));

  // Record from Struct
  let st = Edn::struct_from_pairs(
    "Point",
    &[(EdnTag::new("x"), Edn::Number(100.0)), (EdnTag::new("y"), Edn::Number(-58.0))],
  );
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(iface),
    Edn::str("sum-point"),
    Edn::List(EdnListView(vec![st])),
  ])
  .expect("sum-point struct");
  assert_eq!(res, Edn::Number(42.0));

  // Record returned as Map
  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(iface),
    Edn::str("make-point"),
    Edn::List(EdnListView(vec![Edn::Number(7.0), Edn::Number(8.0)])),
  ])
  .expect("make-point");
  let expected = Edn::map_from_iter([(Edn::tag("x"), Edn::Number(7.0)), (Edn::tag("y"), Edn::Number(8.0))]);
  assert_eq!(res, expected);
}

#[test]
fn rejects_core_wasm_module_cleanly() {
  let core_wat = r#"(module (func (export "main") (param i64) (result i64) local.get 0))"#;
  let wasm = TempWasm::from_wat("core_module", core_wat);
  let err = call_component(vec![
    Edn::str(wasm.path_str()),
    Edn::str(""),
    Edn::str("main"),
    Edn::List(EdnListView(vec![Edn::Number(1.0)])),
  ])
  .expect_err("core module must be rejected");
  assert!(
    err.contains("core WebAssembly module"),
    "expected core module rejection message, got: {err}"
  );
}

#[test]
fn rejects_missing_interface_and_missing_function() {
  let wasm = TempWasm::from_wat("missing_iface", INTERFACE_COMPONENT_WAT);
  let p = wasm.path_str();

  let err = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str("demo:missing/iface@0.1.0"),
    Edn::str("echo-string"),
    Edn::List(EdnListView(vec![Edn::str("hi")])),
  ])
  .expect_err("missing interface must fail");
  assert!(
    err.contains("exported interface 'demo:missing/iface@0.1.0' not found"),
    "err: {err}"
  );

  let err = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str("demo:math/calc@0.1.0"),
    Edn::str("does-not-exist"),
    Edn::List(EdnListView(vec![])),
  ])
  .expect_err("missing function must fail");
  assert!(err.contains("exported function 'does-not-exist' not found"), "err: {err}");
}

#[test]
fn rejects_wrong_arity_and_invalid_numeric_types() {
  let wasm = TempWasm::from_wat("arity", TOP_LEVEL_COMPONENT_WAT);
  let p = wasm.path_str();

  let err = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("add-s32"),
    Edn::List(EdnListView(vec![Edn::Number(1.0)])),
  ])
  .expect_err("wrong arity must fail");
  assert!(err.contains("expects 2 argument(s), got 1"), "err: {err}");

  let err = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("add-s32"),
    Edn::List(EdnListView(vec![Edn::Number(1.5), Edn::Number(2.0)])),
  ])
  .expect_err("fractional s32 must fail");
  assert!(err.contains("exact integer"), "err: {err}");
}

#[test]
fn rejects_component_requiring_ambient_host_imports() {
  let importing_component = r#"
  (component
    (import "wasi:cli/environment@0.2.0" (instance
      (export "get-environment" (func (result (list (tuple string string)))))
    ))
    (core module $m
      (func (export "ping") (result i32) i32.const 1)
    )
    (core instance $i (instantiate $m))
    (func (export "ping") (result s32)
      (canon lift (core func $i "ping")))
  )
  "#;
  let wasm = TempWasm::from_wat("denied_import", importing_component);
  let err = call_component(vec![
    Edn::str(wasm.path_str()),
    Edn::str(""),
    Edn::str("ping"),
    Edn::List(EdnListView(vec![])),
  ])
  .expect_err("component with unsatisfied host import must be denied");
  assert!(err.contains("failed to instantiate"), "err: {err}");
}

#[test]
fn component_cache_reuses_and_invalidates_on_file_update() {
  let v1_wat = r#"
  (component
    (core module $m (func (export "val") (result i32) i32.const 11))
    (core instance $i (instantiate $m))
    (func (export "val") (result s32) (canon lift (core func $i "val")))
  )
  "#;
  let v2_wat = r#"
  (component
    (core module $m
      (func (export "val") (result i32)
        i32.const 20
        i32.const 22
        i32.add))
    (core instance $i (instantiate $m))
    (func (export "val") (result s32) (canon lift (core func $i "val")))
  )
  "#;

  let wasm = TempWasm::from_wat("cache_invalidation", v1_wat);
  let p = wasm.path_str();

  // First call compiles & caches; second call hits cache.
  for _ in 0..2 {
    let res = call_component(vec![
      Edn::str(p.as_str()),
      Edn::str(""),
      Edn::str("val"),
      Edn::List(EdnListView(vec![])),
    ])
    .expect("v1 call");
    assert_eq!(res, Edn::Number(11.0));
  }

  // Overwrite file with a component of different byte length to invalidate cache key.
  let v2_bytes = wat::parse_str(v2_wat).expect("valid v2 component");
  std::fs::write(&wasm.path, v2_bytes).expect("overwrite wasm file");

  let res = call_component(vec![
    Edn::str(p.as_str()),
    Edn::str(""),
    Edn::str("val"),
    Edn::List(EdnListView(vec![])),
  ])
  .expect("v2 call");
  assert_eq!(res, Edn::Number(42.0));
}

#[test]
fn checked_in_math_component_fixture_matches_wat_source() {
  let expected = wat::parse_str(include_str!("fixtures/math-component.wat")).expect("parse fixture wat");
  let actual = include_bytes!("fixtures/math-component.wasm");
  assert_eq!(
    actual.as_slice(),
    expected.as_slice(),
    "tests/fixtures/math-component.wasm is out of sync with math-component.wat"
  );
}
