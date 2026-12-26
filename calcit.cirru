
{}
  :about "|Machine-generated snapshot. Do not edit directly — changes will be overwritten. Use `calcit query` to inspect and `calcit edit`/`calcit tree` to modify. Run `calcit docs agents --contract` before mutations; use `--full` for first orientation or changed contract digest. Manual edits must follow format and schema conventions, then run `calcit edit format`."
  :package |wasmtime
  :entries $ {} $ :default
    {} (:init-fn 'wasmtime.demo/main!) (:reload-fn 'wasmtime.demo/reload!) (:target :native)
      :modules $ []
  :files $ {}
    'wasmtime.core $ %{} 'FileEntry
      :defs $ {}
        'WatSource $ %{} 'CodeEntry
          :doc "|WAT text or CirruQuote passed unchanged to the native parser. Quote roots and WAT validity remain checked by the native binding."
          :code $ quote $ defunion WatSource String CirruQuote
          :schema $ quote UnionDef
        'call-component $ %{} 'CodeEntry
          :doc "|Load a WASI Component (.wasm) from path, instantiate it in a default-deny pure store, and invoke an exported WIT function. Pass empty string for interface to call a top-level export, or \"<ns>:<pkg>/<iface>@<ver>\" for an exported interface."
          :code $ quote $ defn call-component (path interface func-name args)
            &call-dylib-edn (get-dylib-path |/dylibs/libcalcit_wasmtime) |call_component path interface func-name args
          :schema $ quote $ Fn String String String (List Dynamic) (-> Dynamic) (:open :host)
          :tests $ []
            %{} 'TestEntry (:name |top-level-and-interface-calls)
              :code $ quote $ let
                  run-open $ fn ()
                    fn-type $ Fn (-> Unit) (:open :host)
                    let
                        p |tests/fixtures/math-component.wasm
                        iface |demo:math/calc@0.1.0
                      assert= 42 $ call-component p | |add-s32 $ [] 19 23
                      assert= "|hello component" $ call-component p iface |echo-string $ [] "|hello component"
                      assert= 42 $ call-component p iface |sum-list $ [] ([] 10 20 12)
                      assert= 42 $ call-component p iface |sum-point $ []
                        {} (:x 15) (:y 27)
                      , &unit
                run-open
              :tags $ #{} :native :unit
            %{} 'TestEntry (:expect-trap "|exported interface") (:name |rejects-missing-interface)
              :code $ quote $ let
                  run-open $ fn ()
                    fn-type $ Fn (-> Unit) (:open :host)
                    call-component |tests/fixtures/math-component.wasm |demo:missing/iface@0.1.0 |echo-string $ [] |hi
                    , &unit
                run-open
              :tags $ #{} :native :unit
        'format-quote-to-wat $ %{} 'CodeEntry
          :doc "|Format a CirruQuote tree into lisp-style WAT text. Prefer this concrete entry point for quoted Cirru syntax; keep format-to-wat for legacy recursive heterogeneous EDN."
          :code $ quote $ defn format-quote-to-wat (tree)
            let
                value $ &call-dylib-edn (get-dylib-path |/dylibs/libcalcit_wasmtime) |format_to_wat tree
              match (try-decode-map-as value String)
                (:ok result) result
                _ $ raise |Expected-string-from-format_to_wat
          :schema $ quote $ Fn CirruQuote (-> String)
          :tests $ [] $ %{} 'TestEntry (:name |quoted-module)
            :code $ quote $ assert= "|\n(module\n  (func (export \"main\") (param i64)))\n"
              format-quote-to-wat $ cirru-quote $ module
                func (export |main) (param i64)
            :tags $ #{} :native :unit
        'format-to-wat $ %{} 'CodeEntry
          :code $ quote $ defn format-to-wat (tree)
            let
                value $ &call-dylib-edn (get-dylib-path |/dylibs/libcalcit_wasmtime) |format_to_wat tree
              match (try-decode-map-as value String)
                (:ok result) result
                _ $ raise |Expected-string-from-format_to_wat
          :schema $ quote $ Fn Dynamic (-> String) (:open :host)
          :tests $ [] $ %{} 'TestEntry (:name |nil-and-nested-quote)
            :code $ quote $ do
              assert= "|\n42\n" $ format-to-wat 42
              assert= "|\n(module\n  (func (export \"main\") (param i64)))\n" $ format-to-wat $ [] (quote module)
                cirru-quote $ func (export |main) (param i64)
            :tags $ #{} :native :unit
        'run-wat $ %{} 'CodeEntry
          :code $ quote $ defn run-wat (code f-name v0)
            let
                value $ &call-dylib-edn (get-dylib-path |/dylibs/libcalcit_wasmtime) |run_wat code f-name v0
              match (try-decode-map-as value Number)
                (:ok result) result
                _ $ raise |Expected-number-from-run_wat
          :schema $ quote $ Fn WatSource String Number (-> Number)
          :tests $ []
            %{} 'TestEntry (:name |text-and-quoted-wat)
              :code $ quote $ do
                assert= 27 $ run-wat "|(module (func (export \"main\") (param i64) (result i64) local.get 0 i64.const 14 i64.add))" |main 13
                assert= 27 $ run-wat
                  cirru-quote $
                    module $ func (export |main) (param i64) (result i64) (local.get 0) (i64.const 14) (i64.add) (return)
                  , |main 13
              :tags $ #{} :native :unit
            %{} 'TestEntry (:name |safe-integer-boundaries)
              :code $ quote $ let
                  id-wat "|(module (func (export \"main\") (param i64) (result i64) local.get 0))"
                assert= 9007199254740991 $ run-wat id-wat |main 9007199254740991
                assert= -9007199254740991 $ run-wat id-wat |main -9007199254740991
              :tags $ #{} :native :unit
            %{} 'TestEntry (:expect-trap "|exact integer") (:name |rejects-fractional-input)
              :code $ quote $ run-wat "|(module (func (export \"main\") (param i64) (result i64) local.get 0))" |main 1.5
              :tags $ #{} :native :unit
            %{} 'TestEntry (:expect-trap "|safe integer range") (:name |rejects-lossy-i64-return)
              :code $ quote $ run-wat "|(module (func (export \"main\") (param i64) (result i64) i64.const 9007199254740993))" |main 0
              :tags $ #{} :native :unit
      :ns $ %{} 'NsEntry $ :code
        quote $ ns wasmtime.core $ :require
          wasmtime.util :refer $ get-dylib-path
    'wasmtime.demo $ %{} 'FileEntry
      :defs $ {}
        'main! $ %{} 'CodeEntry
          :code $ quote $ defn main! ()
            let
                code
                  cirru-quote $
                    module
                      type $A $ struct (field i32) (field i64)
                      func (export |main) (param i64) (result i64) (local.get 0) (i64.const 14) (i64.add) (return)
                      func (export |demo) (param i64) (result i64)
                        local $t $ ref $A
                        local.set $t $ struct.new $A (i32.const 10) (i64.const 11)
                        struct.get $A 1 $ local.get $t
                  ; :: 'quote $ quote $
                    |module $ |func (|export "|\"main") (|param |i64) (|result |i64) (|local.get |0) (|i64.const |14) (|i64.add) (|return)
              println code
              println $ run-wat code |main 13
              , &unit
          :schema $ quote $ Fn (-> Unit) (:features :io)
        'reload! $ %{} 'CodeEntry
          :code $ quote $ defn reload! () (println "|TODO Reload") &unit
          :schema $ quote $ Fn (-> Unit) (:features :io)
      :ns $ %{} 'NsEntry $ :code
        quote $ ns wasmtime.demo $ :require
          wasmtime.core :refer $ run-wat format-to-wat
    'wasmtime.util $ %{} 'FileEntry
      :defs $ {}
        'get-dylib-ext $ %{} 'CodeEntry
          :code $ quote $ defmacro get-dylib-ext ()
            match (&get-os) (:macos |.dylib) (:windows |.dll) (_ |.so)
          :schema $ quote $ Macro
            -> $ Expr String
            :capabilities :platform-read
        'get-dylib-path $ %{} 'CodeEntry
          :code $ quote $ defn get-dylib-path (p)
            str (or-current-path calcit-dirname) p $ get-dylib-ext
          :schema $ quote $ Fn String (-> String)
        'or-current-path $ %{} 'CodeEntry
          :code $ quote $ defn or-current-path (p)
            if (blank? p) |. p
          :schema $ quote $ Fn String (-> String)
      :ns $ %{} 'NsEntry $ :code
        quote $ ns wasmtime.util $ :require
          wasmtime.$meta :refer $ calcit-dirname calcit-filename
