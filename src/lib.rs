mod component;

pub use component::call_component;

use wasmtime::{Config, Engine, Instance, Module, Store};

use cirru_edn::Edn;
use cirru_parser::{Cirru, format_to_lisp};

calcit_native_ffi::export_buffer_abi_v1!();
calcit_native_ffi::export_edn_buffer_method_v1!(call_component_calcit_ffi_v1, call_component);

/// only implement very simple rules turning symbols in to lisp, NOT SOLID
pub fn format_to_wat(args: Vec<Edn>) -> Result<Edn, String> {
  println!("code: {:?}", args);

  let mut lines: Vec<Cirru> = vec![];

  for x in args {
    lines.push(edn_to_cirru(&x)?);
  }

  Ok(Edn::str(format_to_lisp(&lines)?))
}

calcit_native_ffi::export_edn_buffer_method_v1!(format_to_wat_calcit_ffi_v1, format_to_wat);

/// Largest integer exactly representable in IEEE-754 f64 (2^53 - 1).
pub const MAX_SAFE_INTEGER: i64 = (1_i64 << 53) - 1;

/// Smallest integer exactly representable in IEEE-754 f64 (-(2^53 - 1)).
pub const MIN_SAFE_INTEGER: i64 = -MAX_SAFE_INTEGER;

fn number_to_safe_i64(n: f64) -> Result<i64, String> {
  if !n.is_finite() {
    return Err(format!("run_wat argument must be a finite safe integer, got: {n}"));
  }
  if n.fract() != 0.0 {
    return Err(format!("run_wat argument must be an exact integer, got fractional number: {n}"));
  }
  if n < (MIN_SAFE_INTEGER as f64) || n > (MAX_SAFE_INTEGER as f64) {
    return Err(format!(
      "run_wat argument {n} exceeds exact Calcit Number safe integer range [{MIN_SAFE_INTEGER}, {MAX_SAFE_INTEGER}]"
    ));
  }
  Ok(n as i64)
}

fn safe_i64_to_number(ret: i64) -> Result<f64, String> {
  if !(MIN_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&ret) {
    return Err(format!(
      "run_wat return value {ret} exceeds exact Calcit Number safe integer range [{MIN_SAFE_INTEGER}, {MAX_SAFE_INTEGER}]"
    ));
  }
  Ok(ret as f64)
}

/// currently on i64 is demoed
pub fn run_wat(args: Vec<Edn>) -> Result<Edn, String> {
  if args.len() != 3 {
    return Err(format!("expected 3 arguments, got {}... {:?}", args.len(), args));
  }

  let (wat, f_name, n) = match (&args[0], &args[1], &args[2]) {
    (Edn::Str(code), Edn::Str(f_name), Edn::Number(n)) => ((**code).to_owned(), f_name, n),
    (Edn::Quote(code), Edn::Str(f_name), Edn::Number(n)) => match code {
      Cirru::Leaf(_) => return Err(format!("expected expression, got: {}", code)),
      Cirru::List(xs) => {
        let mut lines: Vec<Cirru> = vec![];

        for x in xs {
          lines.push(x.to_owned());
        }
        (format_to_lisp(&lines)?, f_name, n)
      }
    },
    (_, _, _) => return Err(format!("expected wat and initial number, got: {} {}", args[0], args[1])),
  };

  let arg_i64 = number_to_safe_i64(*n)?;

  print!("wat: {}", wat);

  let config = Config::default().wasm_function_references(true).wasm_gc(true).to_owned();
  let engine = Engine::new(&config).map_err(|e| format!("engine failed: {}", e))?;
  let module = Module::new(&engine, wat).map_err(|e| format!("loading wat: {:?}", e))?;

  let mut store = Store::new(&engine, 0);

  let instance = Instance::new(&mut store, &module, &[]).map_err(|e| format!("instance failed: {}", e))?;
  let entry_fn = instance
    .get_typed_func::<i64, i64>(&mut store, f_name)
    .map_err(|e| format!("get entry failed: {}", e))?;

  let ret = entry_fn
    .call(&mut store, arg_i64) // with an exact safe-integer parameter of i64
    .map_err(|e| format!("falled call: {}", e))?;

  Ok(Edn::Number(safe_i64_to_number(ret)?))
}

calcit_native_ffi::export_edn_buffer_method_v1!(run_wat_calcit_ffi_v1, run_wat);

// quoted code in edn, into Cirru nodes
fn edn_to_cirru(expr: &Edn) -> Result<Cirru, String> {
  match expr {
    Edn::List(xs) => {
      let mut ys: Vec<Cirru> = vec![];
      for x in xs {
        ys.push(edn_to_cirru(x)?);
      }
      Ok(Cirru::List(ys))
    }
    // just use bare symbol...
    Edn::Symbol(s) => Ok(Cirru::leaf(format!("{}", *s))),
    Edn::Str(s) => Ok(Cirru::leaf(format!("|{}", *s))),
    Edn::Tag(k) => Ok(Cirru::leaf(format!("|{}", k))),
    Edn::Bool(b) => Ok(Cirru::leaf(format!("{}", b))),

    Edn::Number(n) => Ok(Cirru::leaf(format!("{}", n))),
    Edn::Nil => Ok(Cirru::leaf("nil")),
    Edn::Quote(q) => Ok(q.to_owned()),
    _ => Err(format!("unexpected edn data for Cirru: {}", expr)),
  }
}

#[cfg(test)]
mod ffi_buffer_tests {
  use super::{calcit_ffi_buffer_free, call_component_calcit_ffi_v1, run_wat_calcit_ffi_v1};
  use calcit_native_ffi::CalcitFfiBuffer;
  use cirru_edn::{Edn, EdnListView};
  use std::slice;

  fn call_ffi(entry: unsafe extern "C" fn(*const u8, usize, *mut CalcitFfiBuffer) -> i32, args: Vec<Edn>) -> (i32, String) {
    let request = cirru_edn::format(&Edn::List(EdnListView(args)), true)
      .expect("format request")
      .into_bytes();
    let mut output = CalcitFfiBuffer::empty();
    // SAFETY: request and output storage remain valid for the synchronous call.
    let status = unsafe { entry(request.as_ptr(), request.len(), &mut output) };
    let bytes = if output.len == 0 {
      Vec::new()
    } else {
      // SAFETY: the adapter returned this initialized response and it remains
      // owned by the module until the free call below.
      unsafe { slice::from_raw_parts(output.ptr, output.len) }.to_vec()
    };
    // SAFETY: `output` came from this module and has not been freed.
    unsafe { calcit_ffi_buffer_free(output) };
    (status, String::from_utf8(bytes).expect("UTF-8 response"))
  }

  fn call_run_wat(args: Vec<Edn>) -> (i32, String) {
    call_ffi(run_wat_calcit_ffi_v1, args)
  }

  #[test]
  fn buffer_adapter_call_component_round_trip_and_error() {
    let comp_wat = r#"
    (component
      (core module $m (func (export "add") (param i32 i32) (result i32) local.get 0 local.get 1 i32.add))
      (core instance $i (instantiate $m))
      (func (export "add") (param "a" s32) (param "b" s32) (result s32)
        (canon lift (core func $i "add")))
    )
    "#;
    let path = std::env::temp_dir().join(format!("calcit_wasmtime_ffi_buf_{}.wasm", std::process::id()));
    std::fs::write(&path, wat::parse_str(comp_wat).expect("component wat")).expect("write temp component");
    let path_str = path.to_string_lossy().into_owned();

    let (status, response) = call_ffi(
      call_component_calcit_ffi_v1,
      vec![
        Edn::str(path_str.as_str()),
        Edn::str(""),
        Edn::str("add"),
        Edn::List(EdnListView(vec![Edn::Number(17.0), Edn::Number(25.0)])),
      ],
    );
    let _ = std::fs::remove_file(&path);
    assert_eq!(status, 0, "response: {response}");
    assert_eq!(cirru_edn::parse(&response).expect("response EDN"), Edn::Number(42.0));

    let (status, response) = call_ffi(call_component_calcit_ffi_v1, vec![]);
    assert_eq!(status, 1);
    assert!(response.contains("expects 4 arguments"), "response: {response}");
  }

  #[test]
  fn buffer_adapter_round_trips_a_successful_call() {
    let wat = "(module (func (export \"main\") (param i64) (result i64) local.get 0 i64.const 14 i64.add))";
    let (status, response) = call_run_wat(vec![Edn::str(wat), Edn::str("main"), Edn::Number(13.0)]);
    assert_eq!(status, 0);
    assert_eq!(cirru_edn::parse(&response).expect("response EDN"), Edn::Number(27.0));
  }

  #[test]
  fn buffer_adapter_returns_business_errors_without_unwinding() {
    let (status, response) = call_run_wat(vec![]);
    assert_eq!(status, 1);
    assert!(response.contains("expected 3 arguments"), "response: {response}");
  }

  #[test]
  fn buffer_adapter_accepts_safe_integer_boundaries() {
    let id_wat = "(module (func (export \"main\") (param i64) (result i64) local.get 0))";
    for &boundary in &[0_i64, -42, super::MAX_SAFE_INTEGER, super::MIN_SAFE_INTEGER] {
      let (status, response) = call_run_wat(vec![Edn::str(id_wat), Edn::str("main"), Edn::Number(boundary as f64)]);
      assert_eq!(status, 0, "boundary {boundary} failed: {response}");
      assert_eq!(cirru_edn::parse(&response).expect("response EDN"), Edn::Number(boundary as f64));
    }
  }

  #[test]
  fn buffer_adapter_rejects_fractional_and_out_of_range_inputs() {
    let id_wat = "(module (func (export \"main\") (param i64) (result i64) local.get 0))";

    let (status, response) = call_run_wat(vec![Edn::str(id_wat), Edn::str("main"), Edn::Number(1.5)]);
    assert_eq!(status, 1);
    assert!(response.contains("exact integer"), "response: {response}");

    let (status, response) = call_run_wat(vec![
      Edn::str(id_wat),
      Edn::str("main"),
      Edn::Number((super::MAX_SAFE_INTEGER as f64) + 2.0),
    ]);
    assert_eq!(status, 1);
    assert!(response.contains("safe integer range"), "response: {response}");

    let err = super::run_wat(vec![Edn::str(id_wat), Edn::str("main"), Edn::Number(f64::NAN)]).expect_err("NaN must be rejected");
    assert!(err.contains("finite safe integer"), "err: {err}");

    let err =
      super::run_wat(vec![Edn::str(id_wat), Edn::str("main"), Edn::Number(f64::INFINITY)]).expect_err("infinity must be rejected");
    assert!(err.contains("finite safe integer"), "err: {err}");
  }

  #[test]
  fn buffer_adapter_rejects_lossy_i64_return_values() {
    let high_wat = "(module (func (export \"main\") (param i64) (result i64) i64.const 9007199254740993))";
    let (status, response) = call_run_wat(vec![Edn::str(high_wat), Edn::str("main"), Edn::Number(0.0)]);
    assert_eq!(status, 1);
    assert!(response.contains("safe integer range"), "response: {response}");

    let low_wat = "(module (func (export \"main\") (param i64) (result i64) i64.const -9007199254740993))";
    let (status, response) = call_run_wat(vec![Edn::str(low_wat), Edn::str("main"), Edn::Number(0.0)]);
    assert_eq!(status, 1);
    assert!(response.contains("safe integer range"), "response: {response}");
  }
}
