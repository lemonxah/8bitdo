set shell := ["bash", "-euo", "pipefail", "-c"]

vivian_host := "10.1.1.4"
vivian_user := "vivian"
image := "docker.io/library/rust:bookworm"

default:
    @just --list

build:
    cargo build --release -p u2gui -p u2ctl

build-portable:
    mkdir -p target/portable
    podman run --rm -v "$PWD":/src:Z -v u2gui-cargo:/usr/local/cargo/registry -e CARGO_TARGET_DIR=/src/target/portable -w /src {{image}} cargo build --release -p u2gui -p u2ctl

stage-local: build
    just _stage target/release

stage-portable: build-portable
    just _stage target/portable/release

_stage dir:
    rm -rf target/stage && mkdir -p target/stage
    cp {{dir}}/u2gui {{dir}}/u2ctl udev/70-8bitdo-u2.rules packaging/u2gui.desktop packaging/u2gui.svg packaging/install.sh packaging/uninstall.sh target/stage/

install who="":
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{who}}" in
        "") just stage-local && sh target/stage/install.sh ;;
        vivian) just install-remote {{vivian_host}} {{vivian_user}} ;;
        *) echo "Unknown target '{{who}}'. Use: just install, just install vivian, or just install-remote <host> [user]" >&2; exit 1 ;;
    esac

install-remote host user=env_var("USER"): stage-portable
    ssh {{user}}@{{host}} 'rm -rf ~/.cache/u2gui-install && mkdir -p ~/.cache/u2gui-install'
    scp target/stage/* {{user}}@{{host}}:.cache/u2gui-install/
    ssh -t {{user}}@{{host}} 'sh ~/.cache/u2gui-install/install.sh; rm -rf ~/.cache/u2gui-install'

uninstall who="":
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{who}}" in
        "") sh packaging/uninstall.sh ;;
        vivian)
            scp packaging/uninstall.sh {{vivian_user}}@{{vivian_host}}:.cache/u2gui-uninstall.sh
            ssh -t {{vivian_user}}@{{vivian_host}} 'sh ~/.cache/u2gui-uninstall.sh; rm -f ~/.cache/u2gui-uninstall.sh' ;;
        *) echo "Unknown target '{{who}}'" >&2; exit 1 ;;
    esac
