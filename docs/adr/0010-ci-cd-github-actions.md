# ADR-0010: CI/CD GitHub Actions-szel és GHCR-rel

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A tárgy követelménye a GitHub funkcióinak (issue-k, Actions) használata.
Minden változtatásnak automatikusan ellenőrzöttnek kell lennie, és az
image-nek reprodukálhatóan kell elkészülnie.

## Megfontolt lehetőségek

1. **GitHub Actions + GitHub Container Registry (GHCR)**
2. GitLab CI (tükrözött repóval)
3. Saját Jenkins

## Döntés

**GitHub Actions + GHCR.** Workflow-k:

| Workflow | Trigger | Lépések |
|----------|---------|---------|
| `ci.yml` | push, pull_request | `cargo fmt --check`, `clippy -D warnings`, `cargo test` (Postgres service containerrel), `cargo sqlx prepare --check` |
| `docker.yml` | push a `main` ágra, `v*` tag | Buildx build, push a `ghcr.io/<owner>/studyroom` registrybe (`sha`, `latest`, semver tagekkel) |
| `security.yml` | push, PR, hetente | Trivy, cargo-deny, CodeQL – lásd [ADR-0011](0011-biztonsagi-vizsgalatok.md) |
| `docs.yml` | `docs/**` változás | Markdown-lint, hivatkozásellenőrzés |

Branch protection a `main` ágon: PR kötelező, zöld CI kötelező, legalább 1
review (csapatmunka esetén). A PR-ek `Closes #N` hivatkozással zárják az
issue-kat.

## Következmények

- ✅ Ingyenes publikus repóhoz; integrált az issue-kkal és PR-ekkel.
- ✅ A `GITHUB_TOKEN`-nel push-olható a GHCR-be, nem kell külön titok.
- ⚠️ A Rust-build lassú → cache (`Swatinem/rust-cache`, a Docker-buildhez `type=gha`).
