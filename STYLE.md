# Code style

Most style is enforced mechanically by the common tools: rustfmt (see
`rustfmt.toml`), clippy with the `[workspace.lints]` table in `Cargo.toml`,
cargo-deny, and cargo-machete, all run as part of `cargo xtask ci`. If a
style rule can be automated, it belongs in those configurations, not in this
document.

The conventions below are the ones the tools cannot enforce.

## Function names

A name says which of four kinds of thing the function is, so a reader knows
what to expect from a call site without opening it.

**Something that does work is a verb phrase**, in the same imperative as its
doc summary: `route`, `resolve_sink`, `format_rerun_hint`, `clean_cargo_env`.
A noun phrase like `desired_links` or `coverage_report` reads as though it
hands back something that already exists, which is the accessor promise
below.

**A predicate is an assertion about its subject**, phrased so the call reads
as a yes/no question: `is_sink()`, `has_ports()`, `may_destroy()`,
`link_exists()`. Not imperative, and never prefixed `check_` or `get_`.

**An accessor is named for the field**: `field_name()` to read and
`set_field_name()` to write, with no `get_`. This is the one case where a
bare noun is right, because nothing is computed.

**Constructors and conversions keep Rust's own conventions**: `new`,
`from_x`, `with_x` to build; `as_x` for a cheap borrow, `to_x` for a copy,
`into_x` to consume.

```rust
fn resolve_channels(rule: &Rule, …) -> Mapping   // does work
fn may_destroy(…) -> bool                        // predicate
fn media_class(&self) -> Option<&str>            // accessor
fn from_props(id: u32, …) -> Option<Self>        // constructor
```

```rust
fn desired_links(rule: &Rule, …) -> Mapping      // no: noun, but does work
fn check_sink(…) -> bool                         // no: predicates assert
fn get_media_class(&self) -> Option<&str>        // no: `get_` prefix
```

## Doc comment summaries

Write a function's summary line as an instruction, not a description of
what the function does to someone else: "Plan the changes…", not "Plans the
changes…". Items that are not actions keep their noun phrases, so an
accessor reads "The node's `media.class`." and a predicate reads "Whether
this is a sink device."

```rust
/// Remove the global with this id, along with the objects that depend on
/// it.
pub fn remove(&mut self, id: u32) -> bool {
```

```rust
/// Removes the global with this id, …          // no: third person
```

## Vertical spacing

### Function bodies

Separate the logical blocks of a function body with blank lines, so that
parse, validate, transform, and return each read as a distinct step:

```rust
pub fn parse(text: &str) -> Result<Vec<Rule>, ConfigError> {
    let table = DeTable::parse(text)?;

    let mut routes = None;
    for (key, value) in table.get_ref() {
        ...
    }

    let Some(routes) = routes else {
        return Err(ConfigError::NoRoutes);
    };

    ...

    Ok(rules)
}
```

### Items

Within a struct or enum, separate fields or variants with blank lines
whenever they carry doc comments or attributes; bare fields may be packed
together.

```rust
enum ConfigError {
    /// The config file could not be read.
    #[error("failed to read {path}: {source}")]
    Io { ... },

    #[error("config contains no routes")]
    NoRoutes,
}
```

## Avoiding unnecessary nesting

### Early returns

Handle the failing or special case first with an early return and keep the
main path at the top indentation level, rather than nesting the interesting
code inside a success-branch `if`/`match` arm. `let … else` is the natural
form for "destructure or bail":

```rust
let Some(routes) = routes else {
    return Err(ConfigError::NoRoutes);
};
let DeValue::Array(entries) = routes.get_ref() else {
    return Err(ConfigError::RoutesType { at });
};
// main path continues unindented with `routes` and `entries` in scope
```

```rust
if let Some(routes) = routes {                 // no: success-path nesting
    if let DeValue::Array(entries) = routes.get_ref() {
        // main path is now two levels deep
    }
}
```

### Extracting helper functions

When nesting accumulates anyway, as with a match inside a loop inside a
match, break the inner levels out into helper functions with focused names
(`compile_selector` → `compile_match` → `compile_channel_targets`), so each
function reads at one or two indentation levels and the nesting lives in
the call graph instead of the code layout.

### Free functions over local closures

When a helper is named, meaning it is bound to a `let` and called by name,
write it as a free function and pass what it needs as arguments, rather
than letting a closure capture it from the enclosing scope. A signature
states the helper's inputs and its return type, can carry a doc comment,
and can be tested on its own:

```rust
/// Read one of a link's endpoint ids.
fn endpoint(props: &HashMap<String, String>, key: &str) -> Option<u32> {
    props.get(key)?.parse().ok()
}

output_node: endpoint(props, "link.output.node")?,
```

```rust
// no: `props` is captured invisibly, and the return type needs a turbofish
let endpoint = |key: &str| props.get(key)?.parse::<u32>().ok();
```

This is about named helpers only. Closures passed directly as arguments to
`filter`, `map`, `retain`, and friends are the idiomatic form and stay as
they are.

## Visibility

Give every item the narrowest visibility that compiles: private first,
`pub(crate)` when another module needs it, `pub` only for what the crate
offers the outside world. Visibility is a claim about who may depend on
something, so widening it invites dependencies that then have to be kept.

```rust
struct PendingLinks(HashSet<(u32, u32)>);   // one module owns it
pub(crate) fn build_link_properties(…)      // the shim calls it
pub enum Event                              // the crate's own interface
```

Never widen visibility to silence a warning.

- **not yet used**: Land this item with the code that uses it.
- **there to serve tests**: move it behind `#[cfg(test)]`, usually into the
  test module itself.

## Imports

### Types

Import types by name and use them unqualified.

```rust
use std::path::PathBuf;

fn workspace_root() -> PathBuf { ... }
```

When two imported types would collide, resolve the conflict with an import
alias rather than qualifying one of them at the use site:

```rust
use std::fmt::Result as FmtResult;
use std::io::Result;
```

### Functions

Qualify function calls by their module name. Import the module, not the
function, and do not spell out the full path at the call site:

```rust
use std::fs;

let config = fs::read_to_string(path)?;   // yes
```

```rust
let config = std::fs::read_to_string(path)?;   // no: full path at call site

use std::fs::read_to_string;
let config = read_to_string(path)?;            // no: bare function import
```
