use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use cirru_edn::{Edn, EdnListView, EdnMapView, EdnSetView, EdnTag};
use wasmtime::component::{Component, Linker, Type, Val};
use wasmtime::{Config, Engine, Store};

use crate::{MAX_SAFE_INTEGER, MIN_SAFE_INTEGER};

/// WebAssembly core module binary header: `\0asm` + version 1 (`0x01 0x00 0x00 0x00`).
const CORE_WASM_HEADER: [u8; 8] = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

/// Upper bound on cached compiled components to prevent unbounded memory growth.
const MAX_CACHED_COMPONENTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ComponentCacheKey {
  path: PathBuf,
  len: u64,
  modified: Option<SystemTime>,
}

fn component_engine() -> Result<&'static Engine, String> {
  static ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();
  ENGINE
    .get_or_init(|| {
      let mut config = Config::new();
      config.wasm_component_model(true);
      Engine::new(&config).map_err(|e| format!("failed to initialize component engine: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn component_cache() -> &'static Mutex<HashMap<ComponentCacheKey, Component>> {
  static CACHE: OnceLock<Mutex<HashMap<ComponentCacheKey, Component>>> = OnceLock::new();
  CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_cached_component(path: &str) -> Result<(PathBuf, Component), String> {
  let canonical_path =
    std::fs::canonicalize(Path::new(path)).map_err(|e| format!("call_component failed to resolve component path '{path}': {e}"))?;
  let metadata = std::fs::metadata(&canonical_path)
    .map_err(|e| format!("call_component failed to stat component '{}': {e}", canonical_path.display()))?;
  let key = ComponentCacheKey {
    path: canonical_path.clone(),
    len: metadata.len(),
    modified: metadata.modified().ok(),
  };

  {
    let cache = component_cache()
      .lock()
      .map_err(|_| "call_component cache lock poisoned".to_string())?;
    if let Some(component) = cache.get(&key) {
      return Ok((canonical_path, component.clone()));
    }
  }

  let bytes = std::fs::read(&canonical_path)
    .map_err(|e| format!("call_component failed to read component '{}': {e}", canonical_path.display()))?;

  if bytes.len() >= CORE_WASM_HEADER.len() && bytes[..CORE_WASM_HEADER.len()] == CORE_WASM_HEADER {
    return Err(format!(
      "call_component expects a WASI Component (.wasm component binary), but '{}' is a core WebAssembly module (use run_wat for core modules)",
      canonical_path.display()
    ));
  }

  let engine = component_engine()?;
  let component = Component::from_binary(engine, &bytes).map_err(|e| {
    format!(
      "call_component failed to compile WASI Component '{}': {e:#}",
      canonical_path.display()
    )
  })?;

  {
    let mut cache = component_cache()
      .lock()
      .map_err(|_| "call_component cache lock poisoned".to_string())?;
    if cache.len() >= MAX_CACHED_COMPONENTS {
      cache.clear();
    }
    cache.insert(key, component.clone());
  }

  Ok((canonical_path, component))
}

fn parse_interface_arg(arg: &Edn) -> Result<Option<&str>, String> {
  match arg {
    Edn::Nil => Ok(None),
    Edn::Str(s) => {
      if s.is_empty() {
        Ok(None)
      } else {
        Ok(Some(s.as_ref()))
      }
    }
    Edn::Enum(e) => match e.variant.as_ref() {
      "none" if e.extra.is_empty() => Ok(None),
      "some" if e.extra.len() == 1 => match &e.extra[0] {
        Edn::Str(s) if !s.is_empty() => Ok(Some(s.as_ref())),
        Edn::Str(_) => Ok(None),
        other => Err(format!("call_component interface (:some ...) expects String, got: {other}")),
      },
      _ => Err(format!(
        "call_component interface argument expects String, Nil, or Option String, got: {arg}"
      )),
    },
    other => Err(format!(
      "call_component interface argument expects String, Nil, or Option String, got: {other}"
    )),
  }
}

fn edn_number_to_exact_i64(n: f64, label: &str) -> Result<i64, String> {
  if !n.is_finite() {
    return Err(format!("call_component {label} argument must be a finite integer, got: {n}"));
  }
  if n.fract() != 0.0 {
    return Err(format!(
      "call_component {label} argument must be an exact integer, got fractional number: {n}"
    ));
  }
  if n < (MIN_SAFE_INTEGER as f64) || n > (MAX_SAFE_INTEGER as f64) {
    return Err(format!(
      "call_component {label} argument {n} exceeds exact Calcit Number safe integer range [{MIN_SAFE_INTEGER}, {MAX_SAFE_INTEGER}]"
    ));
  }
  Ok(n as i64)
}

fn safe_i64_to_number(ret: i64, label: &str) -> Result<f64, String> {
  if !(MIN_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&ret) {
    return Err(format!(
      "call_component {label} return value {ret} exceeds exact Calcit Number safe integer range [{MIN_SAFE_INTEGER}, {MAX_SAFE_INTEGER}]"
    ));
  }
  Ok(ret as f64)
}

fn safe_u64_to_number(ret: u64, label: &str) -> Result<f64, String> {
  if ret > (MAX_SAFE_INTEGER as u64) {
    return Err(format!(
      "call_component {label} return value {ret} exceeds exact Calcit Number safe integer range [0, {MAX_SAFE_INTEGER}]"
    ));
  }
  Ok(ret as f64)
}

fn is_unit_payload(extra: &[Edn]) -> bool {
  extra.is_empty()
    || (extra.len() == 1 && (matches!(&extra[0], Edn::Nil) || matches!(&extra[0], Edn::Symbol(s) if s.as_ref() == "&unit")))
}

fn lookup_field<'a>(edn: &'a Edn, field_name: &str) -> Result<Option<&'a Edn>, String> {
  match edn {
    Edn::Map(map) => {
      if let Some(v) = map.0.get(&Edn::tag(field_name)) {
        return Ok(Some(v));
      }
      if let Some(v) = map.0.get(&Edn::str(field_name)) {
        return Ok(Some(v));
      }
      Ok(None)
    }
    Edn::Struct(rec) => {
      let target = EdnTag::new(field_name);
      for (k, v) in &rec.pairs {
        if *k == target {
          return Ok(Some(v));
        }
      }
      Ok(None)
    }
    other => Err(format!("call_component expects Map or Struct for WIT record value, got: {other}")),
  }
}

fn edn_to_val(edn: &Edn, ty: &Type) -> Result<Val, String> {
  match ty {
    Type::Bool => match edn {
      Edn::Bool(b) => Ok(Val::Bool(*b)),
      other => Err(format!("call_component expects Bool for WIT bool, got: {other}")),
    },
    Type::S8 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "s8")?;
        i8::try_from(v)
          .map(Val::S8)
          .map_err(|_| format!("call_component s8 argument {v} out of range [{}, {}]", i8::MIN, i8::MAX))
      }
      other => Err(format!("call_component expects Number for WIT s8, got: {other}")),
    },
    Type::U8 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "u8")?;
        u8::try_from(v)
          .map(Val::U8)
          .map_err(|_| format!("call_component u8 argument {v} out of range [0, {}]", u8::MAX))
      }
      other => Err(format!("call_component expects Number for WIT u8, got: {other}")),
    },
    Type::S16 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "s16")?;
        i16::try_from(v)
          .map(Val::S16)
          .map_err(|_| format!("call_component s16 argument {v} out of range [{}, {}]", i16::MIN, i16::MAX))
      }
      other => Err(format!("call_component expects Number for WIT s16, got: {other}")),
    },
    Type::U16 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "u16")?;
        u16::try_from(v)
          .map(Val::U16)
          .map_err(|_| format!("call_component u16 argument {v} out of range [0, {}]", u16::MAX))
      }
      other => Err(format!("call_component expects Number for WIT u16, got: {other}")),
    },
    Type::S32 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "s32")?;
        i32::try_from(v)
          .map(Val::S32)
          .map_err(|_| format!("call_component s32 argument {v} out of range [{}, {}]", i32::MIN, i32::MAX))
      }
      other => Err(format!("call_component expects Number for WIT s32, got: {other}")),
    },
    Type::U32 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "u32")?;
        u32::try_from(v)
          .map(Val::U32)
          .map_err(|_| format!("call_component u32 argument {v} out of range [0, {}]", u32::MAX))
      }
      other => Err(format!("call_component expects Number for WIT u32, got: {other}")),
    },
    Type::S64 => match edn {
      Edn::Number(n) => Ok(Val::S64(edn_number_to_exact_i64(*n, "s64")?)),
      other => Err(format!("call_component expects Number for WIT s64, got: {other}")),
    },
    Type::U64 => match edn {
      Edn::Number(n) => {
        let v = edn_number_to_exact_i64(*n, "u64")?;
        u64::try_from(v)
          .map(Val::U64)
          .map_err(|_| format!("call_component u64 argument {v} must be non-negative"))
      }
      other => Err(format!("call_component expects Number for WIT u64, got: {other}")),
    },
    Type::Float32 => match edn {
      Edn::Number(n) => Ok(Val::Float32(*n as f32)),
      other => Err(format!("call_component expects Number for WIT f32, got: {other}")),
    },
    Type::Float64 => match edn {
      Edn::Number(n) => Ok(Val::Float64(*n)),
      other => Err(format!("call_component expects Number for WIT f64, got: {other}")),
    },
    Type::Char => match edn {
      Edn::Str(s) => {
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
          (Some(c), None) => Ok(Val::Char(c)),
          _ => Err(format!("call_component expects single-character String for WIT char, got: '{s}'")),
        }
      }
      other => Err(format!("call_component expects String for WIT char, got: {other}")),
    },
    Type::String => match edn {
      Edn::Str(s) => Ok(Val::String((**s).to_owned())),
      other => Err(format!("call_component expects String for WIT string, got: {other}")),
    },
    Type::List(list_ty) => {
      let elem_ty = list_ty.ty();
      match edn {
        Edn::Buffer(bytes) if matches!(elem_ty, Type::U8) => Ok(Val::List(bytes.iter().map(|b| Val::U8(*b)).collect())),
        Edn::List(items) => {
          let mut vals = Vec::with_capacity(items.0.len());
          for item in &items.0 {
            vals.push(edn_to_val(item, &elem_ty)?);
          }
          Ok(Val::List(vals))
        }
        other => Err(format!("call_component expects List (or Buffer for list<u8>), got: {other}")),
      }
    }
    Type::Record(rec_ty) => {
      let mut fields = Vec::with_capacity(rec_ty.fields().len());
      for field in rec_ty.fields() {
        let field_val = match lookup_field(edn, field.name)? {
          Some(field_edn) => edn_to_val(field_edn, &field.ty)?,
          None if matches!(field.ty, Type::Option(_)) => Val::Option(None),
          None => {
            let kind = if matches!(edn, Edn::Struct(_)) { "struct" } else { "record map" };
            return Err(format!("call_component {kind} is missing field '{}'", field.name));
          }
        };
        fields.push((field.name.to_owned(), field_val));
      }
      Ok(Val::Record(fields))
    }
    Type::Tuple(tup_ty) => match edn {
      Edn::List(items) => {
        let elem_types: Vec<Type> = tup_ty.types().collect();
        if items.0.len() != elem_types.len() {
          return Err(format!(
            "call_component WIT tuple expects {} element(s), got {}",
            elem_types.len(),
            items.0.len()
          ));
        }
        let mut vals = Vec::with_capacity(elem_types.len());
        for (item, elem_ty) in items.0.iter().zip(elem_types.iter()) {
          vals.push(edn_to_val(item, elem_ty)?);
        }
        Ok(Val::Tuple(vals))
      }
      other => Err(format!("call_component expects List for WIT tuple, got: {other}")),
    },
    Type::Option(opt_ty) => {
      let inner_ty = opt_ty.ty();
      match edn {
        Edn::Nil => Ok(Val::Option(None)),
        Edn::Enum(e) => match e.variant.as_ref() {
          "none" if e.extra.is_empty() => Ok(Val::Option(None)),
          "some" if e.extra.len() == 1 => Ok(Val::Option(Some(Box::new(edn_to_val(&e.extra[0], &inner_ty)?)))),
          _ => Ok(Val::Option(Some(Box::new(edn_to_val(edn, &inner_ty)?)))),
        },
        other => Ok(Val::Option(Some(Box::new(edn_to_val(other, &inner_ty)?)))),
      }
    }
    Type::Result(res_ty) => match edn {
      Edn::Tag(t) => match t.ref_str() {
        "ok" if res_ty.ok().is_none() => Ok(Val::Result(Ok(None))),
        "ok" => Err("call_component (:ok ...) result is missing payload".to_string()),
        "err" if res_ty.err().is_none() => Ok(Val::Result(Err(None))),
        "err" => Err("call_component (:err ...) result is missing payload".to_string()),
        _ => Err(format!("call_component expects (:ok ...) or (:err ...) for WIT result, got: {edn}")),
      },
      Edn::Enum(e) => match e.variant.as_ref() {
        "ok" => match res_ty.ok() {
          Some(ok_ty) => match e.extra.as_slice() {
            [] => Err("call_component (:ok ...) result is missing payload".to_string()),
            [payload] => Ok(Val::Result(Ok(Some(Box::new(edn_to_val(payload, &ok_ty)?))))),
            xs => Err(format!("call_component (:ok ...) result expects 1 payload, got {}", xs.len())),
          },
          None => {
            if is_unit_payload(&e.extra) {
              Ok(Val::Result(Ok(None)))
            } else {
              Err(format!(
                "call_component (:ok) for unit WIT result does not take a payload, got: {edn}"
              ))
            }
          }
        },
        "err" => match res_ty.err() {
          Some(err_ty) => match e.extra.as_slice() {
            [] => Err("call_component (:err ...) result is missing payload".to_string()),
            [payload] => Ok(Val::Result(Err(Some(Box::new(edn_to_val(payload, &err_ty)?))))),
            xs => Err(format!("call_component (:err ...) result expects 1 payload, got {}", xs.len())),
          },
          None => {
            if is_unit_payload(&e.extra) {
              Ok(Val::Result(Err(None)))
            } else {
              Err(format!(
                "call_component (:err) for unit WIT result does not take a payload, got: {edn}"
              ))
            }
          }
        },
        _ => Err(format!("call_component expects (:ok ...) or (:err ...) for WIT result, got: {edn}")),
      },
      other => Err(format!(
        "call_component expects (:ok ...) or (:err ...) enum for WIT result, got: {other}"
      )),
    },
    Type::Enum(enum_ty) => {
      let name = match edn {
        Edn::Tag(t) => t.ref_str(),
        Edn::Str(s) => s.as_ref(),
        Edn::Enum(e) => {
          if is_unit_payload(&e.extra) {
            e.variant.as_ref()
          } else {
            return Err(format!("call_component WIT enum case '{}' does not take a payload", e.variant));
          }
        }
        other => {
          return Err(format!(
            "call_component expects Tag, String, or 0-arity Enum for WIT enum, got: {other}"
          ));
        }
      };
      if enum_ty.names().any(|n| n == name) {
        Ok(Val::Enum(name.to_owned()))
      } else {
        Err(format!("call_component unknown WIT enum case '{name}'"))
      }
    }
    Type::Variant(var_ty) => {
      let (name, extra): (&str, &[Edn]) = match edn {
        Edn::Tag(t) => (t.ref_str(), &[]),
        Edn::Enum(e) => (e.variant.as_ref(), e.extra.as_slice()),
        other => return Err(format!("call_component expects Tag or Enum for WIT variant, got: {other}")),
      };
      let case = var_ty
        .cases()
        .find(|c| c.name == name)
        .ok_or_else(|| format!("call_component unknown WIT variant case '{name}'"))?;
      let payload = match (case.ty, extra) {
        (Some(payload_ty), [p]) => Some(Box::new(edn_to_val(p, &payload_ty)?)),
        (Some(_), []) => return Err(format!("call_component WIT variant case '{name}' requires a payload")),
        (Some(_), xs) => {
          return Err(format!(
            "call_component WIT variant case '{name}' expects 1 payload, got {}",
            xs.len()
          ));
        }
        (None, xs) if is_unit_payload(xs) => None,
        (None, _) => return Err(format!("call_component WIT variant case '{name}' does not take a payload")),
      };
      Ok(Val::Variant(name.to_owned(), payload))
    }
    Type::Flags(flags_ty) => {
      let allowed: Vec<&str> = flags_ty.names().collect();
      let raw_items: Vec<&Edn> = match edn {
        Edn::Set(s) => s.0.iter().collect(),
        Edn::List(l) => l.0.iter().collect(),
        other => return Err(format!("call_component expects Set or List for WIT flags, got: {other}")),
      };
      let mut names = Vec::with_capacity(raw_items.len());
      for item in raw_items {
        let name = match item {
          Edn::Tag(t) => t.ref_str(),
          Edn::Str(s) => s.as_ref(),
          other => return Err(format!("call_component WIT flag entry expects Tag or String, got: {other}")),
        };
        if !allowed.contains(&name) {
          return Err(format!("call_component unknown WIT flag '{name}'"));
        }
        if !names.iter().any(|existing| existing == name) {
          names.push(name.to_owned());
        }
      }
      Ok(Val::Flags(names))
    }
    Type::Own(_) | Type::Borrow(_) => Err("call_component does not support WIT resource handles across the EDN boundary".to_string()),
  }
}

#[allow(clippy::mutable_key_type)]
fn val_to_edn(val: &Val, ty: &Type) -> Result<Edn, String> {
  match val {
    Val::Bool(b) => Ok(Edn::Bool(*b)),
    Val::S8(n) => Ok(Edn::Number(*n as f64)),
    Val::U8(n) => Ok(Edn::Number(*n as f64)),
    Val::S16(n) => Ok(Edn::Number(*n as f64)),
    Val::U16(n) => Ok(Edn::Number(*n as f64)),
    Val::S32(n) => Ok(Edn::Number(*n as f64)),
    Val::U32(n) => Ok(Edn::Number(*n as f64)),
    Val::S64(n) => Ok(Edn::Number(safe_i64_to_number(*n, "s64")?)),
    Val::U64(n) => Ok(Edn::Number(safe_u64_to_number(*n, "u64")?)),
    Val::Float32(n) => Ok(Edn::Number(*n as f64)),
    Val::Float64(n) => Ok(Edn::Number(*n)),
    Val::Char(c) => Ok(Edn::str(c.to_string())),
    Val::String(s) => Ok(Edn::str(s.as_str())),
    Val::List(items) => {
      let elem_ty = match ty {
        Type::List(l) => Some(l.ty()),
        _ => None,
      };
      if matches!(elem_ty, Some(Type::U8)) {
        let mut bytes = Vec::with_capacity(items.len());
        for item in items {
          match item {
            Val::U8(b) => bytes.push(*b),
            other => return Err(format!("call_component expected u8 in list<u8>, got: {other:?}")),
          }
        }
        return Ok(Edn::Buffer(bytes));
      }
      let mut out = Vec::with_capacity(items.len());
      for item in items {
        let ety = elem_ty
          .as_ref()
          .ok_or_else(|| "call_component internal type mismatch for WIT list".to_string())?;
        out.push(val_to_edn(item, ety)?);
      }
      Ok(Edn::List(EdnListView(out)))
    }
    Val::Record(fields) => {
      let field_types: HashMap<&str, Type> = match ty {
        Type::Record(r) => r.fields().map(|f| (f.name, f.ty)).collect(),
        _ => HashMap::new(),
      };
      let mut map = HashMap::with_capacity(fields.len());
      for (name, v) in fields {
        let fty = field_types
          .get(name.as_str())
          .ok_or_else(|| format!("call_component internal type mismatch for record field '{name}'"))?;
        map.insert(Edn::tag(name.as_str()), val_to_edn(v, fty)?);
      }
      Ok(Edn::Map(EdnMapView(map)))
    }
    Val::Tuple(items) => {
      let elem_types: Vec<Type> = match ty {
        Type::Tuple(t) => t.types().collect(),
        _ => Vec::new(),
      };
      let mut out = Vec::with_capacity(items.len());
      for (item, ety) in items.iter().zip(elem_types.iter()) {
        out.push(val_to_edn(item, ety)?);
      }
      Ok(Edn::List(EdnListView(out)))
    }
    Val::Option(opt) => match opt {
      None => Ok(Edn::enum_value("none", vec![])),
      Some(inner) => {
        let inner_ty = match ty {
          Type::Option(o) => o.ty(),
          _ => return Err("call_component internal type mismatch for WIT option".to_string()),
        };
        Ok(Edn::enum_value("some", vec![val_to_edn(inner, &inner_ty)?]))
      }
    },
    Val::Result(res) => match res {
      Ok(opt) => {
        let extra = match opt {
          Some(v) => {
            let ok_ty = match ty {
              Type::Result(r) => r
                .ok()
                .ok_or_else(|| "call_component internal type mismatch for WIT result ok".to_string())?,
              _ => return Err("call_component internal type mismatch for WIT result".to_string()),
            };
            vec![val_to_edn(v, &ok_ty)?]
          }
          None => vec![],
        };
        Ok(Edn::enum_value("ok", extra))
      }
      Err(opt) => {
        let extra = match opt {
          Some(v) => {
            let err_ty = match ty {
              Type::Result(r) => r
                .err()
                .ok_or_else(|| "call_component internal type mismatch for WIT result err".to_string())?,
              _ => return Err("call_component internal type mismatch for WIT result".to_string()),
            };
            vec![val_to_edn(v, &err_ty)?]
          }
          None => vec![],
        };
        Ok(Edn::enum_value("err", extra))
      }
    },
    Val::Enum(name) => Ok(Edn::tag(name.as_str())),
    Val::Variant(name, opt) => match opt {
      None => Ok(Edn::tag(name.as_str())),
      Some(v) => {
        let payload_ty = match ty {
          Type::Variant(vt) => vt
            .cases()
            .find(|c| c.name == name.as_str())
            .and_then(|c| c.ty)
            .ok_or_else(|| format!("call_component internal type mismatch for variant case '{name}'"))?,
          _ => return Err("call_component internal type mismatch for WIT variant".to_string()),
        };
        Ok(Edn::enum_value(name.as_str(), vec![val_to_edn(v, &payload_ty)?]))
      }
    },
    Val::Flags(names) => {
      let set = names.iter().map(|n| Edn::tag(n.as_str())).collect();
      Ok(Edn::Set(EdnSetView(set)))
    }
    Val::Resource(_) => Err("call_component cannot marshal WIT resource handle to Calcit EDN".to_string()),
  }
}

/// Load a WASI Component from `path`, instantiate it in a default-deny pure store,
/// and invoke an exported WIT function (either from an exported interface or top-level).
///
/// Expected arguments: `[path, interface, func_name, args_list]`
/// - `path`: `Edn::Str` path to a `.wasm` Component binary
/// - `interface`: `Edn::Str` (`<ns>:<pkg>/<iface>@<ver>` or `""` for top-level), `Edn::Nil`, or `Option String`
/// - `func_name`: `Edn::Str` exported function name
/// - `args_list`: `Edn::List` of argument values marshaled according to the component function's WIT parameter types
pub fn call_component(args: Vec<Edn>) -> Result<Edn, String> {
  if args.len() != 4 {
    return Err(format!(
      "call_component expects 4 arguments (path, interface, func-name, args), got {}",
      args.len()
    ));
  }

  let path = match &args[0] {
    Edn::Str(s) => s.as_ref(),
    other => return Err(format!("call_component path argument expects String, got: {other}")),
  };
  let interface = parse_interface_arg(&args[1])?;
  let func_name = match &args[2] {
    Edn::Str(s) if !s.is_empty() => s.as_ref(),
    Edn::Str(_) => return Err("call_component func-name argument must not be empty".to_string()),
    other => return Err(format!("call_component func-name argument expects String, got: {other}")),
  };
  let call_args = match &args[3] {
    Edn::List(xs) => &xs.0,
    other => return Err(format!("call_component args argument expects List, got: {other}")),
  };

  let (canonical_path, component) = load_cached_component(path)?;
  let engine = component_engine()?;
  let mut store = Store::new(engine, ());
  let linker = Linker::new(engine);

  let instance = linker
    .instantiate(&mut store, &component)
    .map_err(|e| format!("call_component failed to instantiate '{}': {e:#}", canonical_path.display()))?;

  let func = match interface {
    Some(iface_name) => {
      let iface_idx = instance.get_export(&mut store, None, iface_name).ok_or_else(|| {
        format!(
          "call_component exported interface '{iface_name}' not found in '{}'",
          canonical_path.display()
        )
      })?;
      let func_idx = instance.get_export(&mut store, Some(&iface_idx), func_name).ok_or_else(|| {
        format!(
          "call_component exported function '{func_name}' not found in interface '{iface_name}' of '{}'",
          canonical_path.display()
        )
      })?;
      instance.get_func(&mut store, func_idx).ok_or_else(|| {
        format!(
          "call_component export '{func_name}' in interface '{iface_name}' of '{}' is not a function",
          canonical_path.display()
        )
      })?
    }
    None => instance.get_func(&mut store, func_name).ok_or_else(|| {
      format!(
        "call_component top-level exported function '{func_name}' not found in '{}'",
        canonical_path.display()
      )
    })?,
  };

  let param_types = func.params(&store);
  let result_types = func.results(&store);

  if call_args.len() != param_types.len() {
    let target = match interface {
      Some(iface) => format!("{iface}#{func_name}"),
      None => func_name.to_owned(),
    };
    return Err(format!(
      "call_component function '{target}' expects {} argument(s), got {}",
      param_types.len(),
      call_args.len()
    ));
  }

  let mut wasm_args = Vec::with_capacity(param_types.len());
  for (arg_edn, param_ty) in call_args.iter().zip(param_types.iter()) {
    wasm_args.push(edn_to_val(arg_edn, param_ty)?);
  }

  let mut results = vec![Val::Bool(false); result_types.len()];
  func.call(&mut store, &wasm_args, &mut results).map_err(|e| {
    let target = match interface {
      Some(iface) => format!("{iface}#{func_name}"),
      None => func_name.to_owned(),
    };
    format!("call_component execution of '{target}' failed: {e:#}")
  })?;
  func
    .post_return(&mut store)
    .map_err(|e| format!("call_component post-return cleanup failed: {e:#}"))?;

  match results.len() {
    0 => Ok(Edn::Nil),
    1 => val_to_edn(&results[0], &result_types[0]),
    _ => {
      let mut out = Vec::with_capacity(results.len());
      for (val, ty) in results.iter().zip(result_types.iter()) {
        out.push(val_to_edn(val, ty)?);
      }
      Ok(Edn::List(EdnListView(out)))
    }
  }
}
