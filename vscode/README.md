# AETHER Math by nAlyphon

Extension ID: `nalyphon.nalyphon-aether-math`.

Write and run mathematical and probabilistic AETHER programs without installing Rust or the AETHER CLI separately. Each platform-specific VSIX includes the native AETHER 0.2.0 compiler and reference VM.

## Installation

Download a VSIX matching your operating system and architecture from the [AETHER releases](https://github.com/nAlyphon/AETHER-Programming-Language/releases). In VS Code, open Extensions, choose **Install from VSIX…**, select the file, and reload if prompted. Alternatively run `code --install-extension <file.vsix>`.

Create a file named `hello.ae`:

```aether
fn square(x: Float) -> Float {
    return x * x;
}
print(square(3.0));
```

Trust your workspace if prompted. Click the run button in the editor toolbar or use **AETHER: Run Current File** in the Command Palette. The AETHER output channel shows `9`. The language extension provides syntax highlighting, code snippets, built-in completions and hover signatures, and live compiler diagnostics in the Problems panel. The compiler currently reports one error at a time. **AETHER: Show Intermediate Representation** displays verified bytecode.

## Settings

- `aether.diagnostics`: live compiler checks, enabled by default.
- `aether.compilerPath`: absolute path to an alternate AETHER binary; normally leave empty.

Compiler execution is disabled in Restricted Mode. The bundled VM is standalone; native executable generation and formal proof using Z3 remain available through the separate CLI and require the relevant external tools. This extension does not implement a full Language Server Protocol server or debugger.

## AETHER 0.2

Use `Vector`, `Matrix`, `matmul`, `solve`, `sym_diff`, `rk4`, `minimize` and `par_map` with built-in completion and signature help. Open the Command Palette to initialize a project, add a local single-file package, list installed packages, or remove one. Leading imports are resolved relative to the current source file; live checks retain its path for unsaved buffers. Imported-file errors appear with their source path. The package manager is local-only and requires a trusted workspace.

Read the [language specification](https://github.com/nAlyphon/AETHER-Programming-Language/blob/main/specification/language.md) and [standard library reference](https://github.com/nAlyphon/AETHER-Programming-Language/blob/main/specification/library.md) for the language and its capabilities.

MIT license.
