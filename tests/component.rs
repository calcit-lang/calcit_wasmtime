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

/// Comprehensive WASI Component fixture exercising real `calcit.std` (`hash`, `date`, `compress`, `crypto`)
/// and `calcit-regex` WIT patterns:
/// - all remaining primitives (`s8`, `u8`, `s16`, `u16`, `u32`, `u64`, `f32`, `char`)
/// - `list<u8>` (`Edn::Buffer` and `Edn::List`) -> `result<list<u8>, string>`
/// - unit-payload results: `result<_, string>`, `result<u32>`, and bare `result`
/// - `record` with mixed `s32`/`u32` kebab-case fields (`date-parts`) + optional record field (`option<string>`)
/// - `result<option<string>, string>` and `result<list<string>, string>` (`calcit-regex` shapes)
/// - `variant` with unit, `u32`, and `list<u8>` payloads
/// - `enum`, `tuple`, and `flags`
const REAL_WIT_PATTERNS_COMPONENT_WAT: &str = r#"
(component
  (core module $m
    (memory (export "memory") 1)
    (global $bump (mut i32) (i32.const 2048))

    (data (i32.const 512) "input exceeds max-bytes")
    (data (i32.const 544) "input shorter than min-len")
    (data (i32.const 576) "timestamp out of range")
    (data (i32.const 608) "invalid pattern")

    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $ptr i32)
      (local.set $ptr (global.get $bump))
      (global.set $bump (i32.add (local.get $ptr) (local.get 3)))
      (local.get $ptr))

    (func (export "id-i32") (param i32) (result i32) (local.get 0))
    (func (export "add-i32") (param i32 i32) (result i32) (i32.add (local.get 0) (local.get 1)))
    (func (export "add-i64") (param i64 i64) (result i64) (i64.add (local.get 0) (local.get 1)))
    (func (export "mul-f32") (param f32 f32) (result f32) (f32.mul (local.get 0) (local.get 1)))

    ;; decompress-bounded(ptr, len, max_bytes) -> result<list<u8>, string> at retptr 64
    (func (export "decompress-bounded") (param $ptr i32) (param $len i32) (param $max i32) (result i32)
      (if (i32.le_u (local.get $len) (local.get $max))
        (then
          (i32.store8 (i32.const 64) (i32.const 0))
          (i32.store (i32.const 68) (local.get $ptr))
          (i32.store (i32.const 72) (local.get $len)))
        (else
          (i32.store8 (i32.const 64) (i32.const 1))
          (i32.store (i32.const 68) (i32.const 512))
          (i32.store (i32.const 72) (i32.const 23))))
      (i32.const 64))

    ;; validate-min-len(ptr, len, min_len) -> result<_, string> at retptr 64
    (func (export "validate-min-len") (param $ptr i32) (param $len i32) (param $min i32) (result i32)
      (if (i32.ge_u (local.get $len) (local.get $min))
        (then
          (i32.store8 (i32.const 64) (i32.const 0)))
        (else
          (i32.store8 (i32.const 64) (i32.const 1))
          (i32.store (i32.const 68) (i32.const 544))
          (i32.store (i32.const 72) (i32.const 26))))
      (i32.const 64))

    ;; combine-unit-results(r1: result<_, string>, r2: result<u32>, r3: result) -> result<u32> at retptr 64
    (func (export "combine-unit-results")
      (param $d1 i32) (param $ep i32) (param $el i32)
      (param $d2 i32) (param $v2 i32)
      (param $d3 i32)
      (result i32)
      (if (i32.eqz (i32.or (i32.or (local.get $d1) (local.get $d2)) (local.get $d3)))
        (then
          (i32.store8 (i32.const 64) (i32.const 0))
          (i32.store (i32.const 68) (i32.add (local.get $v2) (i32.const 10))))
        (else
          (i32.store8 (i32.const 64) (i32.const 1))))
      (i32.const 64))

    ;; invert-bare-result(r: result) -> result (single flat i32: 0=ok, 1=err)
    (func (export "invert-bare-result") (param i32) (result i32)
      (i32.eqz (local.get 0)))

    ;; utc-parts-demo(ts_ms: s64) -> result<date-parts, string> at retptr 64
    (func (export "utc-parts-demo") (param $ts i64) (result i32)
      (if (i64.lt_s (local.get $ts) (i64.const 0))
        (then
          (i32.store8 (i32.const 64) (i32.const 1))
          (i32.store (i32.const 68) (i32.const 576))
          (i32.store (i32.const 72) (i32.const 22)))
        (else
          (i32.store8 (i32.const 64) (i32.const 0))
          (i32.store (i32.const 68) (i32.const 2026))
          (i32.store (i32.const 72) (i32.const 12))
          (i32.store (i32.const 76) (i32.const 26))
          (i32.store (i32.const 80) (i32.const 17))
          (i32.store (i32.const 84) (i32.const 30))
          (i32.store (i32.const 88) (i32.const 45))
          (i32.store (i32.const 92) (i32.wrap_i64 (i64.rem_u (local.get $ts) (i64.const 1000))))
          (i32.store (i32.const 96) (i32.const 5))))
      (i32.const 64))

    ;; score-query(limit: u32, has_prefix: i32, ptr: i32, len: i32) -> u32
    (func (export "score-query") (param $limit i32) (param $has i32) (param $ptr i32) (param $len i32) (result i32)
      (if (result i32) (local.get $has)
        (then (i32.add (local.get $limit) (i32.mul (local.get $len) (i32.const 100))))
        (else (local.get $limit))))

    ;; find-first-demo(mode: s32, text: string) -> result<option<string>, string> at retptr 64
    (func (export "find-first-demo") (param $mode i32) (param $ptr i32) (param $len i32) (result i32)
      (if (i32.lt_s (local.get $mode) (i32.const 0))
        (then
          (i32.store8 (i32.const 64) (i32.const 1))
          (i32.store (i32.const 68) (i32.const 608))
          (i32.store (i32.const 72) (i32.const 15)))
        (else
          (i32.store8 (i32.const 64) (i32.const 0))
          (if (i32.eqz (local.get $mode))
            (then
              (i32.store8 (i32.const 68) (i32.const 0)))
            (else
              (i32.store8 (i32.const 68) (i32.const 1))
              (i32.store (i32.const 72) (local.get $ptr))
              (i32.store (i32.const 76) (local.get $len))))))
      (i32.const 64))

    ;; pair-strings(a: string, b: string) -> result<list<string>, string> at retptr 64 (elements at 128)
    (func (export "pair-strings") (param $p1 i32) (param $l1 i32) (param $p2 i32) (param $l2 i32) (result i32)
      (i32.store (i32.const 128) (local.get $p1))
      (i32.store (i32.const 132) (local.get $l1))
      (i32.store (i32.const 136) (local.get $p2))
      (i32.store (i32.const 140) (local.get $l2))
      (i32.store8 (i32.const 64) (i32.const 0))
      (i32.store (i32.const 68) (i32.const 128))
      (i32.store (i32.const 72) (i32.const 2))
      (i32.const 64))

    ;; transform-packet(disc, a, b) -> packet at retptr 64
    (func (export "transform-packet") (param $disc i32) (param $a i32) (param $b i32) (result i32)
      (if (i32.eqz (local.get $disc))
        (then
          (i32.store8 (i32.const 64) (i32.const 0)))
        (else
          (if (i32.eq (local.get $disc) (i32.const 1))
            (then
              (i32.store8 (i32.const 64) (i32.const 1))
              (i32.store (i32.const 68) (i32.add (local.get $a) (i32.const 1))))
            (else
              (i32.store8 (i32.const 64) (i32.const 2))
              (i32.store (i32.const 68) (local.get $a))
              (i32.store (i32.const 72) (local.get $b))))))
      (i32.const 64))

    ;; next-mode(m: enum { fast, balanced, strict }) -> enum
    (func (export "next-mode") (param $m i32) (result i32)
      (i32.rem_u (i32.add (local.get $m) (i32.const 1)) (i32.const 3)))

    ;; summarize-tuple-flags(item: tuple<u32, string, list<u8>>, perms: flags) -> tuple<u64, flags> at retptr 64 (8-byte aligned)
    (func (export "summarize-tuple-flags")
      (param $id i32) (param $sp i32) (param $sl i32) (param $bp i32) (param $bl i32) (param $perms i32)
      (result i32)
      (i64.store
        (i32.const 64)
        (i64.add
          (i64.extend_i32_u (local.get $id))
          (i64.extend_i32_u (i32.add (local.get $sl) (local.get $bl)))))
      (i32.store8 (i32.const 72) (i32.or (local.get $perms) (i32.const 1)))
      (i32.const 64))
  )

  (core instance $i (instantiate $m))
  (alias core export $i "memory" (core memory $mem))
  (alias core export $i "realloc" (core func $realloc))

  (type $date_parts (record
    (field "year" s32)
    (field "month" u32)
    (field "day" u32)
    (field "hour" u32)
    (field "minute" u32)
    (field "second" u32)
    (field "millisecond" u32)
    (field "weekday-mon0" u32)))
  (type $query_opts (record (field "limit" u32) (field "prefix" (option string))))
  (type $packet (variant (case "ping") (case "count" u32) (case "payload" (list u8))))
  (type $exec_mode (enum "fast" "balanced" "strict"))
  (type $perms (flags "read" "write" "exec"))
  (type $item_tuple (tuple u32 string (list u8)))
  (type $summary_tuple (tuple u64 $perms))

  (func $echo_s8 (param "v" s8) (result s8) (canon lift (core func $i "id-i32")))
  (func $echo_u8 (param "v" u8) (result u8) (canon lift (core func $i "id-i32")))
  (func $echo_s16 (param "v" s16) (result s16) (canon lift (core func $i "id-i32")))
  (func $echo_u16 (param "v" u16) (result u16) (canon lift (core func $i "id-i32")))
  (func $add_u32 (param "a" u32) (param "b" u32) (result u32) (canon lift (core func $i "add-i32")))
  (func $add_u64 (param "a" u64) (param "b" u64) (result u64) (canon lift (core func $i "add-i64")))
  (func $mul_f32 (param "a" f32) (param "b" f32) (result f32) (canon lift (core func $i "mul-f32")))
  (func $echo_char (param "c" char) (result char) (canon lift (core func $i "id-i32")))

  (func $decompress_bounded (param "input" (list u8)) (param "max-bytes" u32) (result (result (list u8) (error string)))
    (canon lift (core func $i "decompress-bounded") (memory $mem) (realloc $realloc)))
  (func $validate_min_len (param "input" (list u8)) (param "min-len" u32) (result (result (error string)))
    (canon lift (core func $i "validate-min-len") (memory $mem) (realloc $realloc)))
  (func $combine_unit_results
    (param "r1" (result (error string)))
    (param "r2" (result u32))
    (param "r3" (result))
    (result (result u32))
    (canon lift (core func $i "combine-unit-results") (memory $mem) (realloc $realloc)))
  (func $invert_bare_result (param "r" (result)) (result (result))
    (canon lift (core func $i "invert-bare-result")))
  (func $utc_parts_demo (param "timestamp-ms" s64) (result (result $date_parts (error string)))
    (canon lift (core func $i "utc-parts-demo") (memory $mem)))
  (func $score_query (param "opts" $query_opts) (result u32)
    (canon lift (core func $i "score-query") (memory $mem) (realloc $realloc)))
  (func $find_first_demo (param "mode" s32) (param "text" string) (result (result (option string) (error string)))
    (canon lift (core func $i "find-first-demo") (memory $mem) (realloc $realloc)))
  (func $pair_strings (param "a" string) (param "b" string) (result (result (list string) (error string)))
    (canon lift (core func $i "pair-strings") (memory $mem) (realloc $realloc)))
  (func $transform_packet (param "pkt" $packet) (result $packet)
    (canon lift (core func $i "transform-packet") (memory $mem) (realloc $realloc)))
  (func $next_mode (param "m" $exec_mode) (result $exec_mode)
    (canon lift (core func $i "next-mode")))
  (func $summarize_tuple_flags (param "item" $item_tuple) (param "perms" $perms) (result $summary_tuple)
    (canon lift (core func $i "summarize-tuple-flags") (memory $mem) (realloc $realloc)))

  (instance $ops
    (export "date-parts" (type $date_parts))
    (export "query-opts" (type $query_opts))
    (export "packet" (type $packet))
    (export "exec-mode" (type $exec_mode))
    (export "perms" (type $perms))
    (export "echo-s8" (func $echo_s8))
    (export "echo-u8" (func $echo_u8))
    (export "echo-s16" (func $echo_s16))
    (export "echo-u16" (func $echo_u16))
    (export "add-u32" (func $add_u32))
    (export "add-u64" (func $add_u64))
    (export "mul-f32" (func $mul_f32))
    (export "echo-char" (func $echo_char))
    (export "decompress-bounded" (func $decompress_bounded))
    (export "validate-min-len" (func $validate_min_len))
    (export "combine-unit-results" (func $combine_unit_results))
    (export "invert-bare-result" (func $invert_bare_result))
    (export "utc-parts-demo" (func $utc_parts_demo))
    (export "score-query" (func $score_query))
    (export "find-first-demo" (func $find_first_demo))
    (export "pair-strings" (func $pair_strings))
    (export "transform-packet" (func $transform_packet))
    (export "next-mode" (func $next_mode))
    (export "summarize-tuple-flags" (func $summarize_tuple_flags))
  )
  (export "calcit:std-suite/ops@0.1.0" (instance $ops))
)
"#;

#[test]
fn primitives_s8_u8_s16_u16_u32_u64_f32_and_char_round_trip_and_validate() {
  let wasm = TempWasm::from_wat("primitives_suite", REAL_WIT_PATTERNS_COMPONENT_WAT);
  let p = wasm.path_str();
  let iface = "calcit:std-suite/ops@0.1.0";

  let call = |func: &str, args: Vec<Edn>| {
    call_component(vec![
      Edn::str(p.as_str()),
      Edn::str(iface),
      Edn::str(func),
      Edn::List(EdnListView(args)),
    ])
  };

  assert_eq!(call("echo-s8", vec![Edn::Number(-128.0)]).expect("s8 min"), Edn::Number(-128.0));
  assert_eq!(call("echo-s8", vec![Edn::Number(127.0)]).expect("s8 max"), Edn::Number(127.0));
  assert!(
    call("echo-s8", vec![Edn::Number(128.0)])
      .expect_err("s8 overflow")
      .contains("out of range")
  );

  assert_eq!(call("echo-u8", vec![Edn::Number(255.0)]).expect("u8 max"), Edn::Number(255.0));
  assert!(
    call("echo-u8", vec![Edn::Number(-1.0)])
      .expect_err("u8 negative")
      .contains("out of range")
  );

  assert_eq!(
    call("echo-s16", vec![Edn::Number(-32768.0)]).expect("s16 min"),
    Edn::Number(-32768.0)
  );
  assert_eq!(call("echo-u16", vec![Edn::Number(65535.0)]).expect("u16 max"), Edn::Number(65535.0));

  assert_eq!(
    call("add-u32", vec![Edn::Number(4_000_000_000.0), Edn::Number(294_967_295.0)]).expect("u32 max"),
    Edn::Number(4_294_967_295.0)
  );
  assert!(
    call("add-u32", vec![Edn::Number(-1.0), Edn::Number(1.0)])
      .expect_err("u32 negative")
      .contains("out of range")
  );

  assert_eq!(
    call(
      "add-u64",
      vec![Edn::Number(9_000_000_000_000_000.0), Edn::Number(7_199_254_740_991.0)]
    )
    .expect("u64 max safe integer"),
    Edn::Number(9_007_199_254_740_991.0)
  );
  assert!(
    call("add-u64", vec![Edn::Number(9_007_199_254_740_991.0), Edn::Number(2.0)])
      .expect_err("u64 exceeding IEEE-754 safe integer on return")
      .contains("safe integer range")
  );

  assert_eq!(
    call("mul-f32", vec![Edn::Number(1.5), Edn::Number(2.5)]).expect("f32"),
    Edn::Number(3.75)
  );

  assert_eq!(call("echo-char", vec![Edn::str("中")]).expect("unicode char"), Edn::str("中"));
  assert_eq!(call("echo-char", vec![Edn::str("🚀")]).expect("astral char"), Edn::str("🚀"));
  assert!(
    call("echo-char", vec![Edn::str("")])
      .expect_err("empty char")
      .contains("single-character String")
  );
  assert!(
    call("echo-char", vec![Edn::str("ab")])
      .expect_err("multi char")
      .contains("single-character String")
  );
}

#[test]
fn real_calcit_std_and_regex_wit_patterns_round_trip() {
  let wasm = TempWasm::from_wat("std_patterns", REAL_WIT_PATTERNS_COMPONENT_WAT);
  let p = wasm.path_str();
  let iface = "calcit:std-suite/ops@0.1.0";

  let call = |func: &str, args: Vec<Edn>| {
    call_component(vec![
      Edn::str(p.as_str()),
      Edn::str(iface),
      Edn::str(func),
      Edn::List(EdnListView(args)),
    ])
  };

  // 1. `list<u8>` via BOTH `Edn::Buffer` and `Edn::List` -> `result<list<u8>, string>` (`calcit.std` compress/crypto pattern)
  let ok_from_buf = call("decompress-bounded", vec![Edn::Buffer(vec![10, 20, 30, 255]), Edn::Number(8.0)]).expect("buffer -> ok");
  assert_eq!(ok_from_buf, Edn::enum_value("ok", vec![Edn::Buffer(vec![10, 20, 30, 255])]));

  let ok_from_list = call(
    "decompress-bounded",
    vec![
      Edn::List(EdnListView(vec![Edn::Number(0.0), Edn::Number(127.0), Edn::Number(255.0)])),
      Edn::Number(4.0),
    ],
  )
  .expect("list<u8> from Edn::List -> ok Buffer");
  assert_eq!(ok_from_list, Edn::enum_value("ok", vec![Edn::Buffer(vec![0, 127, 255])]));

  let err_exceeded = call("decompress-bounded", vec![Edn::Buffer(vec![1, 2, 3, 4, 5]), Edn::Number(3.0)]).expect("buffer -> err");
  assert_eq!(err_exceeded, Edn::enum_value("err", vec![Edn::str("input exceeds max-bytes")]));

  // 2. Unit-payload results: `result<_, string>`, `result<u32>`, and bare `result` (`result<_, _>`)
  let unit_ok = call("validate-min-len", vec![Edn::Buffer(vec![1, 2, 3]), Edn::Number(2.0)]).expect("result<_, string> ok");
  assert_eq!(unit_ok, Edn::enum_value("ok", vec![]));

  let unit_err = call("validate-min-len", vec![Edn::Buffer(vec![1]), Edn::Number(4.0)]).expect("result<_, string> err");
  assert_eq!(unit_err, Edn::enum_value("err", vec![Edn::str("input shorter than min-len")]));

  // Passing unit-payload results into WIT params using `(:ok)`, `(:ok &unit)`, `(:ok nil)`, `:ok`, `(:err)`
  let combined_ok = call(
    "combine-unit-results",
    vec![
      Edn::enum_value("ok", vec![Edn::sym("&unit")]),
      Edn::enum_value("ok", vec![Edn::Number(32.0)]),
      Edn::tag("ok"),
    ],
  )
  .expect("combine all ok");
  assert_eq!(combined_ok, Edn::enum_value("ok", vec![Edn::Number(42.0)]));

  let combined_err = call(
    "combine-unit-results",
    vec![
      Edn::enum_value("ok", vec![Edn::Nil]),
      Edn::enum_value("err", vec![]),
      Edn::enum_value("ok", vec![]),
    ],
  )
  .expect("combine with unit err");
  assert_eq!(combined_err, Edn::enum_value("err", vec![]));

  assert_eq!(
    call("invert-bare-result", vec![Edn::enum_value("ok", vec![])]).expect("bare ok -> err"),
    Edn::enum_value("err", vec![])
  );
  assert_eq!(
    call("invert-bare-result", vec![Edn::tag("err")]).expect("bare err -> ok"),
    Edn::enum_value("ok", vec![])
  );

  // 3. `calcit:std-date` `result<date-parts, string>` with kebab-case `weekday-mon0` + optional record fields
  let date_ok = call("utc-parts-demo", vec![Edn::Number(1_735_234_245_789.0)]).expect("utc-parts-demo ok");
  let expected_parts = Edn::map_from_iter([
    (Edn::tag("year"), Edn::Number(2026.0)),
    (Edn::tag("month"), Edn::Number(12.0)),
    (Edn::tag("day"), Edn::Number(26.0)),
    (Edn::tag("hour"), Edn::Number(17.0)),
    (Edn::tag("minute"), Edn::Number(30.0)),
    (Edn::tag("second"), Edn::Number(45.0)),
    (Edn::tag("millisecond"), Edn::Number(789.0)),
    (Edn::tag("weekday-mon0"), Edn::Number(5.0)),
  ]);
  assert_eq!(date_ok, Edn::enum_value("ok", vec![expected_parts]));

  let date_err = call("utc-parts-demo", vec![Edn::Number(-1.0)]).expect("utc-parts-demo err");
  assert_eq!(date_err, Edn::enum_value("err", vec![Edn::str("timestamp out of range")]));

  // Record with omitted optional field (`:prefix` omitted -> `None`) and explicit `(:some ...)`
  let score_omitted =
    call("score-query", vec![Edn::map_from_iter([(Edn::tag("limit"), Edn::Number(25.0))])]).expect("record omitted option field");
  assert_eq!(score_omitted, Edn::Number(25.0));

  let score_present = call(
    "score-query",
    vec![Edn::struct_from_pairs(
      "QueryOpts",
      &[
        (EdnTag::new("limit"), Edn::Number(25.0)),
        (EdnTag::new("prefix"), Edn::enum_value("some", vec![Edn::str("std")])),
      ],
    )],
  )
  .expect("struct with some option field");
  assert_eq!(score_present, Edn::Number(325.0));

  // 4. `calcit-regex` `result<option<string>, string>` and `result<list<string>, string>`
  assert_eq!(
    call("find-first-demo", vec![Edn::Number(1.0), Edn::str("match-42")]).expect("find-first some"),
    Edn::enum_value("ok", vec![Edn::enum_value("some", vec![Edn::str("match-42")])])
  );
  assert_eq!(
    call("find-first-demo", vec![Edn::Number(0.0), Edn::str("match-42")]).expect("find-first none"),
    Edn::enum_value("ok", vec![Edn::enum_value("none", vec![])])
  );
  assert_eq!(
    call("find-first-demo", vec![Edn::Number(-1.0), Edn::str("bad")]).expect("find-first err"),
    Edn::enum_value("err", vec![Edn::str("invalid pattern")])
  );

  assert_eq!(
    call("pair-strings", vec![Edn::str("calcit"), Edn::str("wasmtime")]).expect("list<string>"),
    Edn::enum_value("ok", vec![Edn::List(EdnListView(vec![Edn::str("calcit"), Edn::str("wasmtime")]))])
  );

  // 5. `variant` with unit (`ping`), `u32` (`count`), and `list<u8>` (`payload`) cases
  assert_eq!(
    call("transform-packet", vec![Edn::tag("ping")]).expect("variant unit tag"),
    Edn::tag("ping")
  );
  assert_eq!(
    call("transform-packet", vec![Edn::enum_value("ping", vec![])]).expect("variant unit 0-arity enum"),
    Edn::tag("ping")
  );
  assert_eq!(
    call("transform-packet", vec![Edn::enum_value("count", vec![Edn::Number(41.0)])]).expect("variant u32 payload"),
    Edn::enum_value("count", vec![Edn::Number(42.0)])
  );
  assert_eq!(
    call(
      "transform-packet",
      vec![Edn::enum_value("payload", vec![Edn::Buffer(vec![0xca, 0xfe, 0xba, 0xbe])])]
    )
    .expect("variant buffer payload"),
    Edn::enum_value("payload", vec![Edn::Buffer(vec![0xca, 0xfe, 0xba, 0xbe])])
  );

  // 6. `enum` accepting `Edn::Tag`, `Edn::Str`, AND 0-arity `Edn::Enum` (from Calcit nominal `defenum`)
  assert_eq!(call("next-mode", vec![Edn::tag("fast")]).expect("enum tag"), Edn::tag("balanced"));
  assert_eq!(call("next-mode", vec![Edn::str("balanced")]).expect("enum str"), Edn::tag("strict"));
  assert_eq!(
    call("next-mode", vec![Edn::typed_enum("ExecMode", "strict", vec![])]).expect("enum 0-arity typed enum"),
    Edn::tag("fast")
  );

  // 7. `tuple<u32, string, list<u8>>` + `flags` (from `Edn::Set` and deduplicated `Edn::List`) -> `tuple<u64, flags>`
  let summary = call(
    "summarize-tuple-flags",
    vec![
      Edn::List(EdnListView(vec![Edn::Number(100.0), Edn::str("hello"), Edn::Buffer(vec![1, 2, 3])])),
      Edn::List(EdnListView(vec![Edn::tag("write"), Edn::str("exec"), Edn::tag("write")])),
    ],
  )
  .expect("tuple and flags");
  let expected_flags = Edn::Set(cirru_edn::EdnSetView(
    [Edn::tag("read"), Edn::tag("write"), Edn::tag("exec")].into_iter().collect(),
  ));
  assert_eq!(summary, Edn::List(EdnListView(vec![Edn::Number(108.0), expected_flags])));
}
