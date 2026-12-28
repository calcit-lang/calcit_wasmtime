## Calcit Wasmtime Binding

> Call Wasmtime from Calcit.

Browse source in <a href="https://repo.calcit-lang.org/calcit-viewer/?repo=calcit-lang/calcit_wasmtime" target="_blank" rel="noopener noreferrer">Calcit Viewer</a>.

### Usage

under `wasmtime.core`:

```cirru.no-check
; "generate lisp style code from quoted Cirru syntax (concrete CirruQuote entry)"

format-quote-to-wat $ cirru-quote $
  a b
  c d
  e f (g h)
    ;; i j $ k
    l m n

; "legacy open entry for recursive heterogeneous EDN"

format-to-wat $ quote $
  a b
  c d
  e f (g h)
    ;; i j $ k
    l m n

; "currently only demonstrated i64->i64 (exact safe integers within ±(2^53 - 1))"

run-wat "|(module (func (export \"main\") (param i64) (result i64) local.get 0 i64.const 14 i64.add))" |main 13

; "load a WASI Component (.wasm) and call a top-level or WIT interface export"

call-component |tests/fixtures/math-component.wasm | |add-s32 $ [] 19 23
call-component |tests/fixtures/math-component.wasm |demo:math/calc@0.1.0 |echo-string $ [] "|hello component"
call-component |tests/fixtures/math-component.wasm |demo:math/calc@0.1.0 |sum-point $ [] $ {} (:x 15) (:y 27)
```

`call-component` 启用 Wasmtime Component Model 支持，按规范路径 + 文件长度/修改时间缓存编译产物，并以默认拒绝（default-deny）的纯 `Store` 实例化组件；支持顶层导出与版本化 WIT 接口（`<ns>:<pkg>/<iface>@<ver>`），按组件函数签名将 Calcit EDN（Bool、Number、`s8..s64`/`u8..u64`/`f32`/`f64`、`char`、String、Buffer/List、Nil/Option、Map/Struct、含空载荷 `_` 分支的 Result、Enum、Variant、Tuple、Flags）编组为 `wasmtime::component::Val` 并解码返回值，同时显式拒绝裸 core WebAssembly 模块。

`call-component` enables Wasmtime Component Model execution with an in-memory compiled-component cache (keyed by canonical path, length, and mtime) and a default-deny pure `Store`. It resolves top-level or versioned WIT interface exports (`<ns>:<pkg>/<iface>@<ver>`), marshals Calcit EDN values (primitives `bool`, `s8..s64`, `u8..u64`, `f32`, `f64`, `char`, `string`, `list<u8>` via `Buffer` or `List`, `list<T>`, `option<T>`, `result<T, E>` including unit `_` payloads, `record`, `variant`, `enum`, `tuple`, and `flags`) guided by the component function's parameter types, decodes return values back to EDN, and cleanly rejects raw core WebAssembly modules.

### Calcit Native `defwasm-import` 零核心膨胀宿主插件 / Optional Native `defwasm-import` Host Plugin

`libcalcit_wasmtime` 同时作为 Calcit **0.80.5+** Native 解释器执行与测试 `defwasm-import`（如 `calcit.std` 的 `hash`/`date`/`compress`/`crypto` 与 `calcit-regex` 纯函数组件）的可选动态宿主插件，使 `calcit` 核心二进制保持零编译期 `wasmtime` 依赖与零体积膨胀。当宿主动态库位于以下任一路径时，`calcit` Native 运行时会自动发现项目及依赖 `deps.cirru` 中的 `:wasi-components` 清单，并通过 C-safe `call_component_calcit_ffi_v1` 透明桥接调用与还原名义 Struct / Enum 返回值：

1. 环境变量 `CALCIT_WASI_HOST_DYLIB` 指向的动态库文件；
2. 项目本地 `.calcit/modules/calcit_wasmtime/dylibs/libcalcit_wasmtime.{dylib,so}`（Windows 为 `calcit_wasmtime.dll`）；
3. 全局模块缓存 `~/.config/calcit/modules/calcit_wasmtime/dylibs/libcalcit_wasmtime.{dylib,so}`。

未安装该动态库时，`calcit` Native 保持原有的 `E_WASM_IMPORT_UNBOUND` 诊断行为。自 `0.3.1` 起，GitHub Release 附带预编译动态库（`libcalcit_wasmtime-linux-x86_64.so`、`libcalcit_wasmtime-linux-aarch64.so`、`libcalcit_wasmtime-darwin-aarch64.dylib` 及对应 `.sha256` 校验文件），供按需显式启用 `setup-calcit`（`tools: calcit,caps,calcit_wasmtime`）的项目在 CI 中零构建耗时挂载至 `~/.config/calcit/modules/calcit_wasmtime/dylibs/`。

`libcalcit_wasmtime` also serves as the optional zero-core-bloat WASI Component host plugin for executing and testing `defwasm-import` bindings (such as `calcit.std` `hash`/`date`/`compress`/`crypto` and `calcit-regex` components) directly on the Calcit **0.80.5+** Native runtime without linking `wasmtime` into the `calcit` binary. When `libcalcit_wasmtime.{dylib,so}` (`calcit_wasmtime.dll` on Windows) is present via `CALCIT_WASI_HOST_DYLIB`, `<project>/.calcit/modules/calcit_wasmtime/dylibs/`, or `~/.config/calcit/modules/calcit_wasmtime/dylibs/`, `calcit` automatically discovers `:wasi-components` entries in project and module `deps.cirru` manifests, dispatches through `call_component_calcit_ffi_v1`, and rehydrates nominal Struct/Enum return values. When absent, `defwasm-import` continues to report `E_WASM_IMPORT_UNBOUND` on Native. Starting in `0.3.1`, GitHub Releases attach prebuilt dynamic libraries (`libcalcit_wasmtime-linux-x86_64.so`, `libcalcit_wasmtime-linux-aarch64.so`, `libcalcit_wasmtime-darwin-aarch64.dylib` plus `.sha256` sidecars) for opt-in CI setup via `setup-calcit` (`tools: calcit,caps,calcit_wasmtime`).

See [WAT execution boundary](docs/wat-execution.md) for the supported function
shape, synchronous execution, failure behavior, and untrusted-code limits. The
page is indexed by `calcit docs read/search`.

### Develop

macOS 27.2.1 arm64 / Rust 1.94 曾出现 release 动态库 LINKEDIT 对齐加载错误；现显式关闭 release 符号裁剪，同机加载与 native WAT 测试通过，并新增 macOS CI 验证，见 [#42](https://github.com/calcit-lang/calcit_wasmtime/issues/42)。

A release dylib built with Rust 1.94 failed to load on macOS 27.2.1 arm64 due to LINKEDIT alignment. Explicitly disabling release symbol stripping passes loading and native WAT tests on the same host; macOS CI now checks it. See [#42](https://github.com/calcit-lang/calcit_wasmtime/issues/42).

使用者影响：当前源码（模块版本 **0.3.1**）配对 Calcit **0.80.5**（`deps.cirru` `:calcit-version |>=0.80.5`）/ Caps **0.3.0**；已发布的 Git tag **0.3.0** 配对 Calcit **>=0.80.1**，**0.2.9** 配对 Calcit **0.62.0-alpha.4**，**0.2.8** 配对 Calcit **0.58.2**，**0.2.7** 配对 Calcit **0.58.1**，**0.2.6** 配对 Calcit **0.58.0**，**0.2.5** 配对 Calcit **0.57.0**，**0.2.4** 配对 Calcit **0.53.0**，**0.2.3** 仍配对 Calcit **0.51.0**。
`run-wat` 首参数使用 `wasmtime.core/WatSource`，即 `String | CirruQuote` 的透明 union；
原有文本和引用表达式直接传入，运行值与 C-safe ABI 保持。自 0.2.0 起，Dynamic 调用方须先收窄输入种类。CirruQuote 的 list 根、WAT 有效性和 export 形状仍由原 native 检查。

`format-quote-to-wat` 为具体 `CirruQuote` 输入提供零 Dynamic 入口；
`format-to-wat` 继续接受原有递归 EDN List/标量/Quote，保留真实 Dynamic 边界，
不使用伪泛型或递归 union 隐藏它。
`run-wat` 在 `Number <-> i64` 边界显式执行安全整数策略（`[-9007199254740991, 9007199254740991]`）：
拒绝小数、非有限值、超范围输入以及超出精确表示范围的 `i64` 返回值，统一通过既有 `status = 1` 业务错误返回。
Rust crate 版本 0.1.9、Cargo.lock、同步执行与 0/1/2 状态码契约保持不变。候选需完成原 Linux CI
和精确提交评审后发布；现有 tag 不移动。

Current source (module **0.3.1**) targets Calcit **0.80.5** (`:calcit-version |>=0.80.5` in `deps.cirru`) and Caps **0.3.0**; published Git tag **0.3.0** pairs with Calcit **>=0.80.1**, **0.2.9** pairs with Calcit **0.62.0-alpha.4**, **0.2.8** pairs with Calcit **0.58.2**, **0.2.7** pairs with Calcit **0.58.1**, **0.2.6** pairs with Calcit **0.58.0**, **0.2.5** pairs with Calcit **0.57.0**, **0.2.4** pairs with Calcit **0.53.0** and **0.2.3** remains paired with **0.51.0**.
`run-wat` accepts the transparent `WatSource = String | CirruQuote` union. Both existing
forms pass through without wrappers or ABI changes. Since 0.2.0, callers with Dynamic input
must narrow the input kind first.
Quote roots, WAT validity and exports remain native checks. `run-wat` enforces
exact safe-integer conversion within `[-9007199254740991, 9007199254740991]` and
rejects non-finite, fractional, or out-of-range inputs and lossy `i64` results via
the existing `status = 1` business-error boundary.
`format-quote-to-wat` provides a concrete `CirruQuote -> String` entry point, while
`format-to-wat` stays intentionally open for legacy recursive heterogeneous EDN.
Cargo.lock, crate version, synchronous execution and status mapping are unchanged. The candidate still requires
original Linux CI and exact-head review before publication; existing tags stay unchanged.

### 共享 FFI 基础层 / Shared FFI foundation

本模块使用 [`calcit_native_ffi`](https://github.com/calcit-lang/calcit-native-ffi)
维护 C-safe buffer layout、allocator ownership、request decode 与 response
encode。Wasmtime engine/module 执行和现有 0/1/2 业务状态码仍由本仓库维护。

This module uses
[`calcit_native_ffi`](https://github.com/calcit-lang/calcit-native-ffi) for the
C-safe buffer layout, allocator ownership, request decoding, and response
encoding. Wasmtime engine/module execution and the existing 0/1/2 business
status mapping remain owned by this repository.

运行以下检查前，请先安装或选择 Calcit **0.80.5** CLI，并用 `calcit --version` 确认当前版本。

Before running these checks, install or select the Calcit **0.80.5** CLI
and confirm the selected version with `calcit --version`.

```bash
cargo build --locked && cargo build --release --locked
mkdir -p dylibs
# macOS; on Linux copy libcalcit_wasmtime.so instead.
cp target/release/libcalcit_wasmtime.dylib dylibs/
calcit calcit.cirru fix --workflow strict --verify --format json | jq -e '.data.workflow.status == "passed" and .diagnostics == []'
calcit calcit.cirru --check-only --all-defs --include-tests
calcit calcit.cirru --check-only --ns wasmtime.core --ns wasmtime.util --ns wasmtime.demo
calcit calcit.cirru
calcit calcit.cirru test --tag native --require-match
```

Only run the repository's trusted, bounded demo. The usage block above requires
the native library and is intentionally not executed by Markdown checking;
ordinary CI runs the original Rust example and Calcit demo, as well as all
seven public definitions. No fuel or timeout limits are provided for untrusted WAT.

CI Action 使用精确正式 tag，保留原权限和全部门禁，并按既定维护策略接受 tag 可移动风险。
Rust crate 禁止发布；没有 npm 包或前端部署。

CI Actions use exact formal tags, retaining permissions and every gate while accepting mutable-tag risk under the established policy. The Rust crate stays non-publishable; there is no npm package or frontend deployment.

### License

MIT
