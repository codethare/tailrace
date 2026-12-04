#!/usr/bin/env bash
# Verify that every checked OpenSpec task in an active change names its proof.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
changes_dir="$repo_root/openspec/changes"

if [[ ! -d "$changes_dir" ]]; then
    echo "openspec/changes not found under $repo_root" >&2
    exit 1
fi

declare -a task_files=()
while IFS= read -r -d '' file; do
    task_files+=("$file")
done < <(find "$changes_dir" -mindepth 2 -maxdepth 2 -type f -name tasks.md -print0 | sort -z)

declare -a commands=()
declare -A seen=()
failures=0

for file in "${task_files[@]}"; do
    line_no=0
    while IFS= read -r line || [[ -n "$line" ]]; do
        line_no=$((line_no + 1))
        if [[ ! "$line" =~ ^[[:space:]]*-[[:space:]]+\[[xX]\]([[:space:]]|$) ]]; then
            continue
        fi
        if [[ ! "$line" =~ verify:[[:space:]]*(.*)$ ]]; then
            echo "missing verify: $file:$line_no" >&2
            failures=$((failures + 1))
            continue
        fi
        command="${BASH_REMATCH[1]}"
        command="${command#"${command%%[![:space:]]*}"}"
        command="${command%"${command##*[![:space:]]}"}"
        if [[ -z "$command" ]]; then
            echo "empty verify: $file:$line_no" >&2
            failures=$((failures + 1))
        elif [[ "$command" == "none" ]]; then
            continue
        elif [[ -z "${seen[$command]:-}" ]]; then
            seen["$command"]=1
            commands+=("$command")
        fi
    done < "$file"
done

for command in "${commands[@]}"; do
    echo "==> $command"
    if ! (cd "$repo_root" && bash -c "$command"); then
        failures=$((failures + 1))
    fi
done

if ((failures > 0)); then
    echo "OpenSpec task verification failed: $failures problem(s)" >&2
    exit 1
fi

echo "OpenSpec task verification passed: ${#task_files[@]} task file(s), ${#commands[@]} command(s)"
