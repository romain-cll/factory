#!/bin/sh
lint_commit_msg() {
    header=$(sed 's/^[[:space:]]*//' "$1" | grep -v '^#' | grep -m1 -v '^$' | sed 's/[[:space:]]*$//')
    printf '%s' "$header" | grep -Eq '^(feat|fix|docs|ci|chore|refactor|test|perf|build|style|revert)(\([a-z0-9+._-]+\))?: .+$'
}
