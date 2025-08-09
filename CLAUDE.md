# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

Oxc (The Oxidation Compiler) is a collection of high-performance JavaScript and TypeScript tools written in Rust. It includes a parser, linter, formatter, transformer, minifier, and more, all built with a focus on performance (2-100x faster than existing tools) and correctness.

## Common Development Commands

### Build and Testing

- `just ready` - Run full CI pipeline (format, check, test, lint, doc, ast)
- `just check` - Run `cargo ck` (equivalent to `cargo check`)
- `just test` - Run all tests with `cargo test --all-features`
- `just lint` - Run linter with `cargo lint -- --deny warnings`
- `just fmt` - Format all files (cargo fmt + dprint fmt + cargo shear --fix)
- `just fix` - Auto-fix all format and lint issues

### Development Workflow

- `just watch` - Watch for file changes (use with other commands like `just watch 'cargo check'`)
- `just oxlint` - Build oxlint in release mode
- `just example <tool>` - Run examples for parser, formatter, linter (e.g., `just example parser`)

### Linting and Code Quality

- `cargo oxlint` - Build oxlint binary
- `npx oxlint@latest` - Run the linter (no configuration needed)

### Testing Specific Components

- `just conformance` - Run Test262, Babel, and TypeScript conformance tests
- `just coverage` - Run all conformance tests including transform and prettier
- `just test-transform` - Test transformer conformance
- `just test-estree` - Test ESTree conformance

### AST and Code Generation

- `just ast` - Generate AST-related boilerplate (run when AST definitions change)

### Performance and Analysis

- `just benchmark` - Run performance benchmarks
- `just codecov` - Generate code coverage report

## Architecture

### High-Level Structure

```
Foundation Layer:     oxc_allocator, oxc_span, oxc_syntax, oxc_diagnostics, oxc_ast
Core Processing:      oxc_parser, oxc_semantic, oxc_linter, oxc_transformer, oxc_minifier, oxc_codegen
Application Layer:    oxlint (CLI), oxc_language_server, NAPI bindings
```

### Key Design Principles

1. **Arena Allocation**: All components use `oxc_allocator` for zero-copy operations and memory efficiency
2. **Visitor Pattern**: AST traversal uses generated visitor traits for type safety and performance
3. **Shared Infrastructure**: Common error reporting, source positions, and syntax definitions across all tools

### Core Components

- **oxc_allocator**: Arena-based memory allocator for zero-copy operations
- **oxc_ast**: JavaScript/TypeScript AST definitions with clear type distinctions (not estree-compatible)
- **oxc_parser**: Hand-written recursive descent parser, fastest Rust-based JS/TS parser
- **oxc_semantic**: Semantic analysis, scope chain construction, symbol resolution
- **oxc_linter**: ESLint-compatible linter with 400+ rules, 50-100x faster than ESLint
- **oxc_transformer**: Code transformation (TypeScript, React, ES6+)
- **oxc_minifier**: JavaScript minification with dead code elimination
- **oxc_codegen**: AST to source code generation with source maps

### Directory Structure

- `crates/` - Core Rust libraries organized by functionality
- `apps/oxlint/` - Command-line linter application
- `napi/` - Node.js bindings for parser, transform, minify, playground
- `tasks/` - Development tools and test infrastructure
- `editors/vscode/` - VS Code extension

## Development Guidelines

### Code Style

- Follow the extensive Clippy configuration in Cargo.toml (pedantic + nursery lints enabled)
- Use `just fmt` for consistent formatting across Rust and other files
- Run `just lint` to catch warnings that become errors in CI

### Testing Strategy

Oxc has extremely rigorous testing requirements:

- **Conformance Testing**: Test262, Babel, TypeScript compatibility suites
- **Fuzzing**: Extensive fuzz testing for edge cases
- **Snapshot Testing**: Linter diagnostics use snapshot tests
- **Coverage**: Comprehensive code coverage requirements
- **Ecosystem CI**: Testing against top npm packages

### Working with AST

- AST definitions are code-generated - modify files in `crates/oxc_ast/src/ast/` and run `just ast`
- The AST uses distinct types (BindingIdentifier vs IdentifierReference vs IdentifierName) for better type safety
- All AST nodes are allocated in the arena allocator

### Performance Considerations

- Memory allocation uses arena patterns for zero-copy operations
- Parser avoids heap allocations except for arena and short string inlining
- Multi-threaded file processing scales with CPU cores
- Every lint rule is performance-tuned

### Dependencies and Workspace

- Uses Cargo workspace with version unification
- Pinned dependencies for critical components (e.g., bumpalo = "=3.19.0")
- MSRV policy N-2 (currently rust-version = "1.87.0")

## Common Tasks

### Adding New Lint Rules

- Use rule generators: `just new-rule <name>`, `just new-ts-rule <name>`, etc.
- Rules are organized by plugin in `crates/oxc_linter/src/rules/`

### Working with Submodules

- `just submodules` - Update all test conformance submodules
- Test suites are in `tasks/coverage/` for babel, test262, typescript

### Release and Publishing

- Individual crates are published with version 0.81.0
- NAPI packages are published to npm
- Build profiles are optimized for release performance

## Key Files to Understand

- `Cargo.toml` - Workspace configuration with extensive linting rules
- `justfile` - Development command definitions
- `ARCHITECTURE.md` - Detailed system architecture documentation
- `crates/oxc_ast/src/ast/` - AST node definitions
- `crates/oxc_linter/src/rules/` - Lint rule implementations
- `apps/oxlint/src/` - CLI linter implementation
