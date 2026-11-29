# strictix

strictix lints Nix code and fixes what it safely can.

The linter (`strictix`) is a pure-Rust binary with its own Nix parser and zero external crate dependencies (besides `mimalloc` on musl). It reports code that will fail or is likely wrong (option names and paths that don't exist, type errors in literals, dead bindings, shadowing) and suggests simpler forms of code that works. It has 119 rules; 15 are opt-in. A companion binary (`strictix-import`) holds the tree-sitter importers.

## Build and run

```
nix build                  # result/bin/strictix
nix build .#strictix-import # result/bin/strictix-import
nix run . -- check .
nix flake check            # build with the CLI end-to-end tests, the import round-trip check, the locked rename table, and Linux binary self-containment
nix run .#nixpkgs-renames  # rewrite the rename table from the locked nixpkgs
nix develop                # cargo, rustc, rustfmt, clippy
```

`check` exits 1 when it finds anything:

```
$ strictix check slop.nix
slop.nix:6:7: error[dangling-path]: path './missing' does not exist (resolved to missing)
  p = ./missing;
      ^^^^^^^^^
  help: create the file or correct the path
```

## Commands

| Command | Does |
| --- | --- |
| `check [PATH...]` | Lint files or directories (default `.`). |
| `fix [PATH...]` | Apply every safe fix, repeating until nothing changes. `--dry-run` shows the diff. |
| `list` | List rules, marking opt-in ones. |
| `explain CODE` | Print one rule's full description and settings. |

Common flags: `--format human|json`, `--enable CODE`, `--disable CODE` (wins over enable), `--schema options.json`, `--config FILE`, `--ignore-file FILE`.

**`strictix-import [PATH...]`** (with `--generators EXPR`, `--split`, `--dry-run`). A module that points at a source file keeps that data in the module: `text = builtins.readFile ./x.lisp`, `environment.etc."x.css".source = ./x.css` and an entry of a `src` or `patches` list become the finix generator call whose syntax tree, or CSS value, holds the file — `generators.lisp.render (...)`, `generators.cssSource [ ... ]` — written at that option, and the source file is deleted. A file read more than once becomes one binding its sites share, added to the module's own top-level `let` when it has one and to a new one otherwise; a module that never named `generators` gains the argument; a file read by several modules is left for its owner to keep in one place. Nothing is written beside the module, and there is no sidecar form.

A source file is deleted only when nothing else can reach it. It stays a file when another module, a file outside the scanned root, or a file the walk could not read refers to it; when a directory holding it is referenced anywhere other than an `imports`/`modules` list or the argument of `import`, `builtins.import` or `callPackage` (so `let dir = ./nvim;`, `source = ./nvim` and `lib.fileset` calls all keep it); when a path prefix with an interpolation (`./sub${n}/x`) could name its directory; when a file that fails to parse holds any path to it; and when any file in the project treats the flake source as a directory — `self` or `inputs.self` (or their `outPath`/`sourceInfo`) as a `src`/`source`/`path`-style value, as the base of `+ "/x"`, inside an interpolation, or as the argument of `readDir`, `cleanSource`, `filterSource`, `builtins.path`, `toString` or a `lib.fileset`/`lib.sources` function. Attribute selects such as `self.shortRev` or `self.packages.x` and a `self:` fixpoint parameter do not count; `inputs.self` still does inside one.

Languages: css, glsl, javascript, lisp, lua, luau, markdown, patch, python, shell, ts, vbs. Before anything is written, every call is evaluated with nix and must render the original file byte for byte; a file the generator cannot print back exactly stays a file and is named with the line that reads it. `--generators EXPR` names the generator set (default: the current flake's `nix-generators` library). A tree can go two ways: inline at the option (the default), or with `--split` into a `<file>.nix` beside the source that the module imports — `{generators}: generators.lua.render (...)` — which several modules can share, since the file is written once and each site imports it. `checks/import` holds one sample per language; `nix flake check` imports them all and evaluates the result with nix and iets.

## Dependencies

Build: `strictix` uses pure Rust and `mimalloc` on musl targets (zero external crates or C/C++ grammars); `strictix-import` additionally builds the tree-sitter grammars in `Cargo.lock`. Linux Nix builds produce fully static musl binaries (0 dynamic libraries, 1 store path each). `deprecated-package-alias` carries `crates/lints/data/nixpkgs-renames.tsv`, every `'OLD' has been renamed to 'NEW'` warning alias in the locked nixpkgs' `pkgs/top-level/aliases.nix`, written by `nix run .#nixpkgs-renames` and compared by `nix flake check`; after `nix flake update nixpkgs`, run it again. Run time: nothing for `strictix` (`check`, `fix`, `list`, `explain`). `strictix-import` calls `nix` to evaluate the default `--generators` flake, to render each conversion before writing it, and to run the flake's `formatter` when it has one. The `unformatted-file` rule runs whatever formatter you configure.

## Config

`strictix.toml` in the current directory, or `--config FILE`:

| Key | Meaning |
| --- | --- |
| `[lint] enabled = [...]` | Turn on opt-in rules. |
| `[lint] disabled = [...]` | Turn rules off. |
| `[lint] schema = "options.json"` | Option schema for the option checks. |
| `[lint] generated = [...]` | Path prefixes of generated data files, skipped by rules about hand-maintained data. |
| `[schemas] "prefix" = "file.json"` | Per-path schema; longest prefix wins, `""` turns option checks off there. |
| `[lint.RULE] ...` | That rule's settings; `strictix explain RULE` lists them. |

`.strictixignore` lists paths to skip. A full-line `# strictix: disable-next-line=CODE` comment silences one rule on the next line.

To make a schema from any module evaluation `e`:

```
nix eval --impure --json --expr 'let lib = (builtins.getFlake (toString ./.)).inputs.nixpkgs.lib; e = ...; in { options = builtins.listToAttrs (map (o: { name = o.name; value = { type = o.type or ""; }; }) (lib.optionAttrSetToDocList e.options)); }'
```

## Verification

Strictix keeps only end-to-end tests that run the built binaries and check their output: `crates/cli/tests`, `crates/import-cli/tests`, and the `import-inline` check. It has no unit tests. Add an end-to-end test only after a bug has escaped, and show that it fails on the old build. For a behavior-preserving change, also compare `check` output and the files `fix` writes against the previous binary on real repositories such as ~/finix, using a disposable copy for `fix`.

## License

AGPL-3.0-only. See [LICENSE](./LICENSE).
