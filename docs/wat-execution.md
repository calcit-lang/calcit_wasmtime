---
title: "WAT execution boundary"
summary: "Format quoted Calcit data as WAT and synchronously execute a constrained i64-to-i64 Wasmtime export"
scope: "module"
kind: "guide"
category: "wasm"
aliases:
  - "calcit wasmtime"
  - "run WAT"
  - "WebAssembly runtime"
  - "format-to-wat"
  - "run-wat"
  - "i64 wasm function"
  - "执行 WebAssembly"
entry_for:
  - "wasmtime.core/format-quote-to-wat"
  - "wasmtime.core/format-to-wat"
  - "wasmtime.core/run-wat"
---

# WAT execution boundary

`format-quote-to-wat` 接受具体 `CirruQuote` 并生成 lisp 风格 WAT 文本，推荐用于常规引用语法；
`format-to-wat` 继续接受递归异构 EDN（List、Symbol、String、Tag、Bool、Number、Nil、Quote），保留原有开放边界。
`run-wat` 首参数使用 `wasmtime.core/WatSource`（String 或 CirruQuote 的透明 union），
继续接受 WAT 文本或引用表达式；其余参数为导出函数名和一个安全整数。
Dynamic 调用方须先在边界收窄，引用是否为 list 根仍由 native 检查。

`format-quote-to-wat` takes a concrete `CirruQuote` and formats it into lisp-style WAT text; prefer it for quoted Cirru syntax.
`format-to-wat` preserves the legacy open boundary for recursive heterogeneous EDN inputs.
`run-wat` takes `wasmtime.core/WatSource` (String or CirruQuote) as its first argument,
followed by an export name and one exact safe integer argument. Dynamic callers must narrow at
the boundary; the native parser still checks that quoted inputs have list roots.
The selected export must have the shape `i64 -> i64`; its result is returned as Calcit `Number`.

```cirru.no-check
wasmtime.core/run-wat
  "|(module (func (export \"main\") (param i64) (result i64) local.get 0 i64.const 1 i64.add))"
  |main
  41
```

Compilation, instantiation, and execution are synchronous. Invalid WAT, missing exports, type mismatches, traps, and argument-shape errors raise through the native boundary. The current adapter creates a fresh engine, module, store, and instance per call; it is a small execution bridge rather than a cached service runtime.

## Numeric boundary / 数值边界

Because Calcit `Number` is an IEEE-754 `f64`, exact integer round-tripping is only
guaranteed within the safe integer range `[-9007199254740991, 9007199254740991]`
(`-(2^53 - 1)` to `2^53 - 1`). `run-wat` enforces this contract explicitly through
the existing business-error boundary (`status = 1`):

- Non-finite (`NaN`, `±inf`), fractional (such as `1.5`), or out-of-range inputs are rejected before execution.
- Wasm `i64` return values outside `[-9007199254740991, 9007199254740991]` (such as `9007199254740993`) are rejected instead of being silently rounded.

由于 Calcit `Number` 为 IEEE-754 `f64`，只有安全整数范围 `[-9007199254740991, 9007199254740991]`
（`-(2^53 - 1)` 至 `2^53 - 1`）能够精确往返。`run-wat` 在现有业务错误边界（`status = 1`）下显式执行该策略：

- 非有限值（`NaN`、`±inf`）、小数（如 `1.5`）或超出安全整数范围的输入会在执行前被拒绝。
- 超出 `[-9007199254740991, 9007199254740991]` 的 Wasm `i64` 返回值（如 `9007199254740993`）会被显式拒绝，不再静默舍入。

## Safety and placement

The current API does not configure fuel, epoch interruption, memory limits, WASI, imports, timeout, or cancellation. Do not execute untrusted WAT from a WebSocket message or HTTP request: valid code can consume excessive CPU or memory and block the Calcit host thread.

Run trusted, bounded modules during explicit system work outside serial updater and render paths. If realtime applications need user-provided modules later, add resource limits and cancellable task execution before exposing that capability; return typed completion/failure messages through the bounded event path.
