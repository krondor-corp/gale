ARGS ?=
# Feature selection for test/check/lint. Defaults to default features;
# pass CARGO_FEATURES=--all-features to include optional features (e.g. `fastembed`).
CARGO_FEATURES ?=

.PHONY: help
help: ## Show this help message
	@echo 'Usage: make [target] [ARGS=...]'
	@echo ''
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
	 | awk 'BEGIN {FS = ":.*## "}; {printf "  %-14s %s\n", $$1, $$2}'

.PHONY: check
check: ## Run the quality gate: fmt-check, clippy, cargo check (what CI runs)
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets $(CARGO_FEATURES) -- -D warnings
	cargo check --workspace --all-targets $(CARGO_FEATURES)

# `--locked` keeps `cargo install` on the versions in Cargo.lock
# instead of re-resolving deps. `cargo build` already respects it.
.PHONY: install
install: ## Install the `gale` binary into ~/.cargo/bin (release)
	cargo install --path crates/gale-cli --bin gale --force --locked
	@echo "Run 'gale --help' to see all commands."

# Iterate with `cargo build -p gale-cli`, then re-run `gale`.
.PHONY: install-dev
install-dev: ## Symlink ~/.cargo/bin/gale to the debug build (fast iteration)
	cargo build -p gale-cli
	@bin="$${CARGO_HOME:-$$HOME/.cargo}/bin"; mkdir -p "$$bin"; \
	 rm -f "$$bin/gale"; ln -s "$(CURDIR)/target/debug/gale" "$$bin/gale"; \
	 echo "Installed (dev symlink): $$bin/gale -> target/debug/gale"

.PHONY: uninstall
uninstall: ## Remove the `gale` binary (dev symlink or release install)
	@bin="$${CARGO_HOME:-$$HOME/.cargo}/bin/gale"; \
	 if [ -L "$$bin" ]; then rm -f "$$bin"; echo "Removed dev symlink: $$bin"; \
	 elif [ -x "$$bin" ]; then cargo uninstall gale-cli 2>/dev/null || rm -f "$$bin"; echo "Removed: $$bin"; \
	 else echo "Nothing at: $$bin"; fi

.PHONY: deps
deps: ## Download dependencies into the cargo cache
	cargo fetch

.PHONY: build
build: ## Build all Rust packages (ARGS=--release for an optimized build)
	cargo build --workspace $(ARGS)

.PHONY: test
test: ## Run all tests
	cargo test --workspace $(CARGO_FEATURES)

.PHONY: bench
bench: ## Run Criterion benchmarks
	cargo bench --workspace $(ARGS)

.PHONY: lint
lint: ## Run clippy linter
	cargo clippy --workspace --all-targets $(CARGO_FEATURES) -- -D warnings

.PHONY: fmt
fmt: ## Format code
	cargo fmt --all

.PHONY: fmt-check
fmt-check: ## Check code formatting
	cargo fmt --all -- --check

.PHONY: refresh-data
refresh-data: ## Re-fetch and rebuild vendored CSVs in data/
	uv run --no-project scripts/refresh-data.py

# Dev-only: needs uv (https://docs.astral.sh/uv/). Tests never run this;
# they read the committed fixture.
.PHONY: ref-fixtures
ref-fixtures: ## Regenerate the statsmodels conditional-logit fixture (needs uv)
	uv run scripts/ref_logit.py
# The site: static files in site/src, the simulator from crates/gale-wasm.
SITE_DIST := site/dist
SITE_PORT ?= 8000

.PHONY: site
site: ## Build the GitHub Pages site (wasm package + static files) into site/dist
	rm -rf $(SITE_DIST)
	mkdir -p $(SITE_DIST)/img
	wasm-pack build crates/gale-wasm --target web --release --no-pack --out-dir $(CURDIR)/$(SITE_DIST)/pkg
	rm -f $(SITE_DIST)/pkg/.gitignore
	cp site/src/* $(SITE_DIST)/
	cp docs/sim/*.svg $(SITE_DIST)/img/
	touch $(SITE_DIST)/.nojekyll
	@echo "Built $(SITE_DIST). Serve it with 'make site-serve'."

.PHONY: site-serve
site-serve: ## Serve site/dist at http://localhost:8000 (SITE_PORT=…)
	@test -f $(SITE_DIST)/index.html || { echo "No $(SITE_DIST); run 'make site' first."; exit 1; }
	python3 -m http.server $(SITE_PORT) --directory $(SITE_DIST)

.PHONY: pages
pages: site ## Publish the built site into docs/ (served by GitHub Pages from main:/docs); commit the result
	rm -rf docs/pkg docs/img docs/*.html docs/*.js docs/*.css
	cp -r $(SITE_DIST)/* docs/
	touch docs/.nojekyll

.PHONY: site-check
site-check: ## Check the wasm build against the native fixed-seed fixture and time 1,000 applicants
	node site/scripts/check-wasm.mjs $(SITE_DIST)/pkg

.PHONY: clean
clean: ## Clean cargo build artifacts and site/dist
	cargo clean
	rm -rf $(SITE_DIST)
