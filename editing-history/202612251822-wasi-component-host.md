# 新增 WASI Component 宿主调用入口 / Add WASI Component host invocation (`call-component`)

- 在 `Cargo.toml` 启用 `wasmtime` 的 `component-model` 特性，新增 `src/component.rs` 实现 `call_component` 及 C-safe `call_component_calcit_ffi_v1` 导出：支持基于规范路径与文件长度/修改时间的编译缓存、默认拒绝（default-deny）纯 `Store` 实例化、顶层导出与 WIT 接口解析，以及按组件函数签名驱动的 EDN <-> `wasmtime::component::Val` 类型编组，显式拒绝裸 core WebAssembly 模块。
- 在 `calcit.cirru` 通过 `calcit edit` 新增 `wasmtime.core/call-component` 封装、`Fn` schema 与 native `:tests`，并同步更新 `deps.cirru` 至 Calcit `0.79.0`、补充 `tests/component.rs`、FFI buffer 适配器测试及 `tests/fixtures/math-component.{wat,wasm}`。

- Enabled the `component-model` feature on `wasmtime` in `Cargo.toml` and added `src/component.rs` with `call_component` and the versioned C-safe export `call_component_calcit_ffi_v1`, providing an in-memory compiled-component cache (canonical path + len/mtime), default-deny pure `Store` instantiation, top-level and WIT interface export resolution, type-guided EDN <-> `wasmtime::component::Val` marshaling, and explicit rejection of core WebAssembly modules.
- Added `wasmtime.core/call-component` with schema and native `:tests` to `calcit.cirru` via `calcit edit`, upgraded `deps.cirru` to Calcit `0.79.0`, and added Rust integration tests (`tests/component.rs`), FFI buffer adapter tests, and `tests/fixtures/math-component.{wat,wasm}`.
