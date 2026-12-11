#!/bin/sh
set -u
. "$(dirname "$0")/lib/lint-commit-msg.sh"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0

expect_ok() {
    printf '%s' "$2" > "$tmp/msg"
    if lint_commit_msg "$tmp/msg"; then
        echo "OK   (valid)   $1"
    else
        echo "FAIL (should pass) $1"
        fail=1
    fi
}

expect_err() {
    printf '%s' "$2" > "$tmp/msg"
    if lint_commit_msg "$tmp/msg"; then
        echo "FAIL (should fail) $1"
        fail=1
    else
        echo "OK   (invalid) $1"
    fi
}

expect_ok "type+scope+desc" 'feat(api): encrypted secrets
'
expect_ok "type without scope" 'fix: fixes parsing
'
expect_ok "body and comment ignored" 'docs(ui.md): rules R1-R9

commit body
# comment
'
expect_err "non-conventional" 'AGENTS.md: rule added
'
expect_err "missing colon-space" 'feat(api) adds a thing
'
expect_err "unknown type" 'feature(api): wrong type
'
expect_err "empty scope" 'feat(): empty scope
'
expect_err "empty description" 'feat(api): 
'
expect_err "empty message" ''
expect_err "uppercase type" 'FEAT(api): nope
'

if [ "$fail" -eq 0 ]; then
    echo "lint-commit-msg: all fixtures OK"
else
    echo "lint-commit-msg: FAILURES" >&2
fi
exit "$fail"
