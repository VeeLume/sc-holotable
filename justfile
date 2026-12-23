# Your repo owns this file — the template never overwrites it (copier _skip_if_exists).
# Shared recipes live in common.just, kept in sync via `copier update`. `just --list` to see all.
import? 'common.just'

default:
    @just --list

# --- repo-local recipes below (add yours here) ---

# Only rustdoc reads this; it turns a broken intra-doc link into a build error.
export RUSTDOCFLAGS := "-D rustdoc::broken_intra_doc_links"

# API docs live in rustdoc (there is no docs/ dir): broken links and doctests
# that no longer compile are the staleness signal. The umbrella's module links
# only resolve with its features on, so it is checked separately.
doc-check:
    cargo doc --no-deps --keep-going --workspace --exclude sc-extract-generated --exclude sc-holotable
    cargo doc --no-deps -p sc-holotable --features full
    cargo test --doc --workspace

# What `verify` and `probes` build with. The crate selection is fixed on
# purpose: Cargo unifies features over the selected crates, so every other `-p`
# set compiles the generated bindings and all crates above them again. The
# other tools and the umbrella are left out because their features would grow
# the bindings.
probe_build := "cargo build --profile probe --workspace --exclude sc-holotable --exclude sc-generator --exclude sc-regen --exclude sc-bench --exclude sc-explorer --exclude sc-cargo-viewer"

# Check the library against the installed game (`just verify loot` runs only
# the checks with that in their name, `--list` names them). See sc-verify.
verify *filters:
    {{ probe_build }} --bin sc-verify
    target/probe/sc-verify {{ filters }}

# Build the named examples (of any crate) and run them, three at a time (each
# holds about 2.3 GB). Output: target/probes/<name>.txt. For looking at data;
# examples that need a feature (`--features full`, `payout`) or arguments run
# through `cargo run`.
probes +names:
    {{ probe_build }} {{ prepend("--example=", names) }}
    @mkdir -p target/probes
    @failed=0; running=""; count=0; \
    finish() { for pid in $running; do wait "$pid" || failed=1; done; running=""; }; \
    for name in {{ names }}; do \
        ( "target/probe/examples/$name" > "target/probes/$name.txt" 2>&1; code=$?; echo "$name: exit $code"; exit $code ) & \
        running="$running $!"; count=$((count + 1)); \
        if [ $((count % 3)) -eq 0 ]; then finish; fi; \
    done; \
    finish; exit $failed
