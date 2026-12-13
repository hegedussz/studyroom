# Biztonsági szabályzat

## Sérülékenység bejelentése

Kérjük, **ne nyiss nyilvános issue-t**. Használd a GitHub
[privát sérülékenység-bejelentését](https://github.com/hegedussz/studyroom/security/advisories/new)
(*Security → Report a vulnerability*). 5 munkanapon belül válaszolunk.

## Automatikus vizsgálatok

| Eszköz | Mit vizsgál | Mikor |
|--------|-------------|-------|
| Trivy (repo) | Ismert CVE-k a függőségekben, commitolt titkok, Dockerfile/compose/workflow konfigurációs hibák | push, PR, hetente |
| Trivy (image) | A kész konténerimage OS- és könyvtárcsomagjai | minden image build után |
| cargo-deny | Rust crate-ek a RustSec advisory adatbázis alapján, tiltott/duplikált crate-ek, ismeretlen források | push, PR, hetente |
| CodeQL | Statikus kódelemzés (Rust, GitHub Actions workflow-k) | push, PR, hetente |
| Dependabot | Sérülékeny és elavult függőségek frissítése PR-rel | hetente + riasztásra azonnal |
| Secret scanning + push protection | Titkok (tokenek, kulcsok) a repóban | folyamatosan (GitHub) |

A találatok a repó **Security → Code scanning / Dependabot** lapján jelennek meg.
A HIGH/CRITICAL súlyosságú, javítással rendelkező sérülékenységek pirosra
állítják a CI-t, így ilyen PR nem olvasztható be.
