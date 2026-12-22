prefix := "/usr/local"

# Default: run lint + tests + release build
default: test build

# Build optimized release binary
build:
    cargo build --release

# Run clippy + unit/integration tests
test:
    cargo clippy --all-targets -- -D warnings
    cargo test

# Install binary, runtime layouts.json, manpage, and .desktop into /usr/local
install: build
    sudo install -Dm755 target/release/nirikeyboardtool {{prefix}}/bin/nirikeyboardtool
    sudo install -Dm644 assets/layouts.json {{prefix}}/share/nirikeyboardtool/layouts.json
    sudo install -Dm644 packaging/nirikeyboardtool.1 {{prefix}}/share/man/man1/nirikeyboardtool.1
    sudo install -Dm644 packaging/nirikeyboardtool.desktop {{prefix}}/share/applications/nirikeyboardtool.desktop

# Rootless user-local install (~/.local/bin + ~/.local/share)
install-user: build
    install -Dm755 target/release/nirikeyboardtool ~/.local/bin/nirikeyboardtool
    install -Dm644 assets/layouts.json ~/.local/share/nirikeyboardtool/layouts.json
    install -Dm644 packaging/nirikeyboardtool.1 ~/.local/share/man/man1/nirikeyboardtool.1
    install -Dm644 packaging/nirikeyboardtool.desktop ~/.local/share/applications/nirikeyboardtool.desktop

# Uninstall from /usr/local
uninstall:
    sudo rm -f {{prefix}}/bin/nirikeyboardtool \
               {{prefix}}/share/nirikeyboardtool/layouts.json \
               {{prefix}}/share/man/man1/nirikeyboardtool.1 \
               {{prefix}}/share/applications/nirikeyboardtool.desktop
