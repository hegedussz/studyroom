# ADR-0012: Kézzel indított élesítés GitHub Actionsből, Ansible-lel

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-15

## Kontextus és probléma

Az éles változatot egyetlen szerverre kell kitenni. Csak ellenőrzött változat
mehet ki, emberi döntésre, és a titkokat nem szabad kézzel másolgatni.

## Megfontolt lehetőségek

1. **GitHub Actions + Ansible SSH-n**
2. Minden merge után automatikus kitétel
3. A szerver maga figyeli és húzza le az új image-et (pl. Watchtower)
4. Saját (self-hosted) GitHub runner a szerveren

## Döntés

**GitHub Actions + Ansible**, kézi indítással és jóváhagyással.

- A `Deploy` workflow csak a `main` olyan commitját teszi ki, amelynek CI,
  Security és Docker image futása sikeres (a Docs is, ha futott). Erre azért is
  szükség van, mert az image a vizsgálata előtt kerül a GHCR-be.
- A `production` környezet jóváhagyáshoz kötött, és csak a `main` érheti el.
- Két playbook, mindkettőt a workflow futtatja: a `site.yml` (rendszergazdaként)
  előkészíti a szervert, a `deploy.yml` (`deploy` felhasználóként) kiteszi a
  változatot.
- **Titkok:** minden jelszót a workflow állít be. A belsők a szerveren
  keletkeznek, ott maradnak, és a workflow-ból cserélhetők. Az SMTP-jelszó és az
  SSH-kulcs a `production` környezet titka.
- **Tanúsítvány:** a Caddy kéri és újítja meg a Let's Encrypttől.
- **Visszaállás:** kitétel előtt mentés készül; hiba esetén az előző változat
  indul újra. Az adatbázis nem áll vissza, ezért egy migráció csak úgy
  módosíthatja a sémát, hogy az előző változat is működjön vele.

Saját runnert nyilvános repóhoz nem használunk: egy idegen PR kódot futtathatna
a szerveren.

## Következmények

- ✅ Egy gombnyomás, ellenőrzött változattal és automatikus visszaállással.
- ✅ A jelszavakat senkinek sem kell ismernie vagy másolnia.
- ⚠️ A `deploy` felhasználó a Docker miatt gyakorlatilag root jogú, ezért a
  kulcsát csak a `production` környezet kaphatja meg.
- ⚠️ Oszlop vagy tábla törlése két kiadást igényel.
- ⚠️ Kitételkor rövid kiesés lehet, amíg az új konténer elindul.
