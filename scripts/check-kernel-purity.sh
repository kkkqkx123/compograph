#!/usr/bin/env bash
# Verify that the kernel crates stay free of UI-framework dependencies.
#
# The host-portable core design (docs/plan/compograph-host-portable-core-design.md)
# forbids the kernel crates from depending on any UI framework; host-specific
# code lives in crates/host-gpui (and future host adapters) and the
# application layer. This check resolves each kernel crate's normal
# dependency tree and fails when a UI framework crate shows up anywhere.
#
# Usage: scripts/check-kernel-purity.sh   (run from the compograph workspace root)

set -euo pipefail

KERNEL_CRATES=(
    compograph-types
    compograph-geometry
    compograph-graph
    compograph-layout
    compograph-render
    compograph-interact
)

# Crate names whose presence anywhere in a kernel dependency tree breaks the
# framework-agnostic seam. `--prefix depth` emits "depth name v0.1.0 (path)";
# awk picks the package-name field so source paths (which contain this repo's
# own `gpui-kit` checkout) never take part in the match.
failures=0
for crate in "${KERNEL_CRATES[@]}"; do
    if hits=$(cargo tree -e normal --prefix depth -p "$crate" 2>&1 | awk '{print $2}' | grep -Ei '^(gpui|cpui|egui|eframe|epaint|emath|ecolor)([-_]|$)'); then
        echo "FAIL: kernel crate '$crate' depends on a UI framework:"
        echo "$hits" | sed 's/^/    /'
        failures=$((failures + 1))
    else
        echo "ok: $crate"
    fi
done

if [ "$failures" -ne 0 ]; then
    echo
    echo "$failures kernel crate(s) leaked a UI-framework dependency."
    echo "Host-specific code belongs in crates/host-* or the application layer."
    exit 1
fi

echo
echo "All kernel crates are UI-framework free."
