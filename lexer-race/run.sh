#!/usr/bin/env bash
# Race the DTL lexers on every *.html under a folder.
# usage: ./run.sh <templates-dir> [repeat] [lexers, comma separated]
set -euo pipefail
cd "$(dirname "$0")"

dir=$(realpath "${1:?usage: ./run.sh <templates-dir> [repeat] [lexers]}")
repeat=${2:-100}
lexers=${3:-noop,upstream,local,linear,agentic,mason}

# mason's crate links pyo3: it needs a Python to build against and libpython to start.
PYO3_PYTHON=$(realpath ../.venv/bin/python)
LD_LIBRARY_PATH=$("$PYO3_PYTHON" -c 'import sysconfig; print(sysconfig.get_config_var("LIBDIR"))')
export PYO3_PYTHON LD_LIBRARY_PATH

cargo build --release --quiet

list=$(mktemp)
trap 'rm -f "$list"' EXIT
find "$dir" -mindepth 1 \( -name node_modules -o -name '.*' \) -prune -o -name '*.html' -type f -print | sort > "$list"

# One pass each first: the non-text token counts show whether the lexers agree.
for lexer in ${lexers//,/ }; do
    target/release/lexer-race "$lexer" "$list" 1
done

name=$(basename "$dir")
hyperfine -N --warmup 2 -L lexer "$lexers" --command-name '{lexer}' \
    --export-markdown "results-$name.md" --export-json "results-$name.json" \
    "target/release/lexer-race {lexer} $list $repeat"
