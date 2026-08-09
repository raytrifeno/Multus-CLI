#!/usr/bin/env bash
set -euo pipefail

BINARY_NAME="multus"
LEGACY_CARGO_DIR="$HOME/.cargo/bin"
PRIMARY_DIR="$HOME/.local/bin"
SYSTEM_DIR="/usr/local/bin"

if [[ -t 1 && -z "${NO_COLOR:-}" && "${TERM:-dumb}" != "dumb" ]]; then
    C_BRAND=$'\033[1;38;5;208m'
    C_OK=$'\033[32m'
    C_DIM=$'\033[2m'
    C_OFF=$'\033[0m'
else
    C_BRAND="" C_OK="" C_DIM="" C_OFF=""
fi

RULE="────────────────────────────────────────────"
removed=0

step() {
    printf '\n%s>%s %s\n' "$C_BRAND" "$C_OFF" "$1"
}

ok() {
    printf '  %s✓%s %s\n' "$C_OK" "$C_OFF" "$1"
}

remove_file_if_exists() {
    local path="$1"
    [[ -f "$path" ]] || return 0
    rm -f "$path"
    ok "Removed $path"
    removed=$((removed + 1))
}

remove_installer_lines() {
    local profile="$1" before after
    [[ -f "$profile" ]] || return 0
    before="$(cat "$profile")"
    after="$(printf '%s\n' "$before" | sed '/# Added by Multus installer/,+1d')"
    [[ "$before" == "$after" ]] && return 0
    printf '%s' "$after" > "$profile"
    ok "Cleaned $profile"
}

printf '\n%sMULTUS%s  %sUninstall%s\n' "$C_BRAND" "$C_OFF" "$C_DIM" "$C_OFF"
printf '%s%s%s\n' "$C_DIM" "$RULE" "$C_OFF"

step "Removing binaries"
remove_file_if_exists "${PRIMARY_DIR}/${BINARY_NAME}"
remove_file_if_exists "${LEGACY_CARGO_DIR}/${BINARY_NAME}"
if [[ -w "$SYSTEM_DIR" ]]; then
    remove_file_if_exists "${SYSTEM_DIR}/${BINARY_NAME}"
fi
[[ "$removed" -gt 0 ]] || printf '  %sNothing to remove.%s\n' "$C_DIM" "$C_OFF"

step "Restoring shell profiles"
remove_installer_lines "$HOME/.profile"
remove_installer_lines "$HOME/.bashrc"
remove_installer_lines "$HOME/.zshrc"

printf '\n%s%s%s\n' "$C_DIM" "$RULE" "$C_OFF"
printf '  %sDone.%s Run %shash -r%s if this shell still finds multus.\n\n' \
    "$C_OK" "$C_OFF" "$C_BRAND" "$C_OFF"
