#!/usr/bin/env bash
set -euo pipefail

REPO_OWNER="raytrifeno"
REPO_NAME="Multus-CLI"
BINARY_NAME="multus"
INSTALL_DIR_DEFAULT="${HOME}/.local/bin"
LEGACY_CARGO_BIN="${HOME}/.cargo/bin"
UI_MODE="auto"
DRY_RUN=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run)
            DRY_RUN=1
            shift
            ;;
        --ui-mode)
            if [[ $# -lt 2 ]]; then
                echo "--ui-mode requires a value: auto, interactive or compact" >&2
                exit 1
            fi
            UI_MODE="$2"
            shift 2
            ;;
        -h|--help)
            cat <<'EOF'
Usage: install.sh [--dry-run] [--ui-mode auto|interactive|compact]

  --dry-run    Show what would happen without changing anything.
  --ui-mode    Terminal layout for the installed CLI.
               compact keeps the interactive screens on one column.
EOF
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 1
            ;;
    esac
done

case "$UI_MODE" in
    auto|interactive|compact) ;;
    *)
        echo "Invalid --ui-mode: $UI_MODE (expected auto, interactive or compact)" >&2
        exit 1
        ;;
esac

# Colour only for a real terminal, so `curl | bash` logs stay readable.
if [[ -t 1 && -z "${NO_COLOR:-}" && "${TERM:-dumb}" != "dumb" ]]; then
    C_BRAND=$'\033[1;38;5;208m'
    C_OK=$'\033[32m'
    C_DIM=$'\033[2m'
    C_ERR=$'\033[31m'
    C_OFF=$'\033[0m'
else
    C_BRAND="" C_OK="" C_DIM="" C_ERR="" C_OFF=""
fi

RULE="────────────────────────────────────────────"

banner() {
    printf '\n%sMULTUS%s  %sDocument toolkit%s\n' "$C_BRAND" "$C_OFF" "$C_DIM" "$C_OFF"
    printf '%s%s%s\n' "$C_DIM" "$RULE" "$C_OFF"
}

field() {
    printf '  %-14s %s\n' "$1" "$2"
}

step() {
    printf '\n%s>%s %s\n' "$C_BRAND" "$C_OFF" "$1"
}

ok() {
    printf '  %s✓%s %s\n' "$C_OK" "$C_OFF" "$1"
}

fail() {
    printf '\n  %s✗ %s%s\n\n' "$C_ERR" "$1" "$C_OFF" >&2
    exit 1
}

has_cmd() {
    command -v "$1" >/dev/null 2>&1
}

path_contains_dir() {
    [[ ":$PATH:" == *":$1:"* ]]
}

resolve_asset_name() {
    local os_name arch_name
    case "$(uname -s)" in
        Linux) os_name="linux" ;;
        Darwin) os_name="macos" ;;
        *) fail "Unsupported operating system: $(uname -s)" ;;
    esac

    case "$(uname -m)" in
        x86_64|amd64) arch_name="x64" ;;
        arm64|aarch64)
            [[ "$os_name" == "macos" ]] || fail "No Linux release build for $(uname -m) yet."
            arch_name="arm64"
            ;;
        *) fail "Unsupported architecture: $(uname -m)" ;;
    esac

    printf 'multus-%s-%s.tar.gz' "$os_name" "$arch_name"
}

platform_label() {
    printf '%s (%s)' "$(uname -s)" "$(uname -m)"
}

resolve_install_dir() {
    if path_contains_dir "$LEGACY_CARGO_BIN"; then
        mkdir -p "$LEGACY_CARGO_BIN"
        if [[ -w "$LEGACY_CARGO_BIN" ]]; then
            printf '%s' "$LEGACY_CARGO_BIN"
            return
        fi
    fi
    if [[ -w "/usr/local/bin" ]]; then
        printf '/usr/local/bin'
        return
    fi
    printf '%s' "$INSTALL_DIR_DEFAULT"
}

shell_profiles() {
    local profiles=("$HOME/.profile")
    case "$(basename "${SHELL:-}")" in
        bash) profiles+=("$HOME/.bashrc") ;;
        zsh) profiles+=("$HOME/.zshrc") ;;
    esac
    printf '%s\n' "${profiles[@]}"
}

append_to_profiles() {
    local line="$1" profile
    while IFS= read -r profile; do
        [[ -f "$profile" ]] || touch "$profile"
        grep -Fqs "$line" "$profile" && continue
        printf '\n# Added by Multus installer\n%s\n' "$line" >> "$profile"
    done < <(shell_profiles)
}

ensure_path_contains_install_dir() {
    local install_dir="$1"
    [[ "$install_dir" == "$INSTALL_DIR_DEFAULT" ]] || return 0
    path_contains_dir "$install_dir" && return 0

    export PATH="$install_dir:$PATH"
    append_to_profiles 'export PATH="$HOME/.local/bin:$PATH"'
    ok "Added $install_dir to PATH"
}

apply_ui_mode() {
    [[ "$UI_MODE" == "compact" ]] || return 0
    append_to_profiles 'export MULTUS_TUI_COMPACT=1'
    export MULTUS_TUI_COMPACT=1
    ok "Compact layout enabled"
}

banner
has_cmd curl || fail "curl is required."
has_cmd tar || fail "tar is required."

asset_name="$(resolve_asset_name)"
download_url="https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/latest/download/${asset_name}"
install_dir="$(resolve_install_dir)"

field "Platform" "$(platform_label)"
field "Release" "$asset_name"
field "Install to" "$install_dir"
field "UI mode" "$UI_MODE"

if [[ "$DRY_RUN" -eq 1 ]]; then
    step "Dry run"
    ok "Nothing was downloaded or changed."
    printf '\n'
    exit 0
fi

tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/multus-install-XXXXXX")"
archive_path="${tmp_dir}/${asset_name}"
extract_dir="${tmp_dir}/extract"
trap 'rm -rf "$tmp_dir"' EXIT
mkdir -p "$extract_dir" "$install_dir"

step "Downloading"
if [[ -t 1 ]]; then
    curl -fL --progress-bar "$download_url" -o "$archive_path" || fail "Download failed: $download_url"
else
    curl -fsSL "$download_url" -o "$archive_path" || fail "Download failed: $download_url"
fi
ok "Fetched $(du -h "$archive_path" | cut -f1)"

step "Installing"
tar -xzf "$archive_path" -C "$extract_dir" || fail "Could not extract $asset_name."
binary_path="${extract_dir}/${BINARY_NAME}"
[[ -f "$binary_path" ]] || fail "Archive did not contain ${BINARY_NAME}."

install -m 755 "$binary_path" "${install_dir}/${BINARY_NAME}"
ok "Installed ${install_dir}/${BINARY_NAME}"

ensure_path_contains_install_dir "$install_dir"
apply_ui_mode
hash -r 2>/dev/null || true

version="$("${install_dir}/${BINARY_NAME}" --version 2>/dev/null || printf 'unknown')"
printf '\n%s%s%s\n' "$C_DIM" "$RULE" "$C_OFF"
printf '  %sReady%s  %s\n' "$C_OK" "$C_OFF" "$version"
if path_contains_dir "$install_dir"; then
    printf '  Run %smultus%s to start.\n\n' "$C_BRAND" "$C_OFF"
else
    printf '  Open a new terminal, then run %smultus%s.\n\n' "$C_BRAND" "$C_OFF"
fi
