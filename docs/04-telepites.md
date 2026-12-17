# 4. Éles telepítés

Egy szerveren, docker compose-zal fut minden: Caddy (HTTPS), az alkalmazás,
Keycloak és PostgreSQL. Kifelé csak a Caddy 80-as és 443-as portja nyílik.

## 4.1 Előfeltételek

- Ubuntu vagy Debian szerver legalább 2 GB memóriával, kulcsos SSH-hozzáféréssel
- A szerverre mutató domain; a 80-as és 443-as port elérhető az internetről.
  A Caddy így magától kér és újít Let's Encrypt tanúsítványt.
- SMTP-hozzáférés

## 4.2 Egyszeri beállítás

Minden jelszót a Deploy workflow állít be; a szerveren nem kell parancsot futtatni.

1. A deploy kulcs **publikus** felét add meg a szerver létrehozásakor (root vagy
   jelszó nélküli `sudo`-joggal rendelkező felhasználó kulcsaként).
2. A GitHubon a **Settings → Environments → production** alatt:

   | Név | Típus | Érték |
   | --- | --- | --- |
   | `DEPLOY_SSH_KEY` | titok | a deploy kulcs privát fele |
   | `SMTP_PASSWORD` | titok | az SMTP-szolgáltatótól kapott jelszó |
   | `DEPLOY_HOST`, `DEPLOY_PORT` | változó | a szerver címe, SSH-portja (alapból 22) |
   | `DEPLOY_ADMIN` | változó | rendszergazda felhasználó (alapból `root`) |
   | `DEPLOY_KNOWN_HOSTS` | változó | a szerver SSH-ujjlenyomata (`ssh-keyscan` kimenete, ellenőrizve) |
   | `DOMAIN` | változó | a szerverre mutató domain |
   | `MAIL_FROM` | változó | a levelek feladója |
   | `SMTP_HOST`, `SMTP_PORT`, `SMTP_USER` | változó | SMTP-kiszolgáló; 465: TLS, más port: STARTTLS (alapból 587) |
   | `ACME_STAGING` | változó | `true`: próba-tanúsítvány; nem kötelező |

3. **Actions → Deploy → Run workflow**, művelet: *szerver előkészítése és kitétel*.
   Ez telepíti a Dockert, beállítja a tűzfalat, a `deploy` felhasználót és a napi
   mentést, letiltja a jelszavas SSH-belépést, majd kiteszi az alkalmazást.

**Jelszavak:** a belsők (adatbázis, Keycloak) az első kitételkor keletkeznek a
szerver `/opt/studyroom/secrets` mappájában. Cseréjük: *belső jelszavak cseréje és
kitétel*. Az SMTP-jelszó cseréjéhez írd át a titkot, és indíts új kitételt.
Jelszót soha ne adj meg a workflow indításakor: a repó nyilvános, a napló is.

Első próbához érdemes az `ACME_STAGING` változót `true` értékre állítani: a
böngésző ilyenkor figyelmeztet, de nem fogy a Let's Encrypt kérési korlátja. Ha
minden rendben, töröld, és indíts új kitételt.

### eduID

Az SP metaadata: `https://<domain>/kc/realms/studyroom/broker/eduid/endpoint/descriptor`.
A regisztráció után vedd fel a `production` környezet változói közé, majd indíts
kitételt; a workflow a Keycloakban is beállítja:
`EDUID_IDP_ENTITY_ID`, `EDUID_SSO_URL`, `EDUID_METADATA_URL`, `EDUID_SLO_URL`
(az utolsó nem kötelező). Amíg az `EDUID_SSO_URL` üres, az eduID-belépés ki van
kapcsolva.

### Google

1. A Google Cloud Console-ban hozz létre egy „Web application” típusú OAuth
   klienst ezzel a visszatérési címmel:
   `https://<domain>/kc/realms/studyroom/broker/google/endpoint`
2. A `production` környezetbe a `GOOGLE_CLIENT_ID` **változóként**, a
   `GOOGLE_CLIENT_SECRET` **titokként** kerüljön, majd indíts kitételt.

A kezdőlapon csak a beállított belépési módok gombja jelenik meg.

## 4.3 Kitétel és visszaállás

**Actions → Deploy → Run workflow**, majd a jóváhagyás. Parancssorból:
`gh workflow run deploy.yml`.

1. Ellenőrzi, hogy a commit minden futása sikeres.
2. Menti az adatbázisokat.
3. Kiteszi az új változatot, és megvárja, hogy kívülről is elérhető legyen.
4. Hiba esetén az előző változatot indítja újra.

Régebbi változathoz add meg a commitját; a Deploy workflow előtti commitok így
nem tehetők ki. A migrációk visszafelé nem futnak le, ezért egy migráció nem
törölhet olyat, amit az előző változat még használ (ADR-0012).

## 4.4 Üzemeltetés a szerveren

```bash
sudo -iu deploy && cd /opt/studyroom
alias prod='docker compose --env-file .env.prod -f docker-compose.yml -f docker-compose.prod.yml'
```

Adminisztrátori jog adása belépés után:

```bash
prod exec db psql -U studyroom -c \
  "UPDATE users SET role = 'admin' WHERE lower(email) = lower('valaki@example.hu')"
```

**Fióktörlés (NFR-4):** a felhasználó a profiljában törölheti a fiókját. Ez az
alkalmazás adatait törli; a Keycloakban a neve, az e-mail-címe és a külső fiók
kapcsolata megmarad, mert az alkalmazásnak szándékosan nincs joga a
Keycloak-felhasználók kezeléséhez. Ha kéri, a „fiók törölve” naplósor `subject`
értékével törölhető:

```bash
prod exec -T keycloak bash -s << 'SH'
kcadm() { /opt/keycloak/bin/kcadm.sh "$@" --config /tmp/kcadm.config; }
KC_CLI_PASSWORD=$KC_BOOTSTRAP_ADMIN_PASSWORD kcadm config credentials --realm master \
  --server "http://localhost:8080$KC_HTTP_RELATIVE_PATH" --user "$KC_BOOTSTRAP_ADMIN_USERNAME"
kcadm delete users/<subject> -r studyroom
rm /tmp/kcadm.config
SH
```

A mentésekből a törölt adatok 14 nap alatt kopnak ki.

**Mentés:** naponta 02:30-kor és minden kitétel előtt a `backups/` mappába, 14
napig. Kézzel: `./deploy/backup.sh`. A mentés személyes adatokat és jelszavakat
tartalmaz, és a szerverrel együtt elveszhet: rendszeresen másold máshova,
titkosítva (NFR-4).

**Visszatöltés** (a jelenlegi adatok elvesznek):

```bash
prod stop app keycloak
for adatbazis in studyroom keycloak; do
  prod exec -T db pg_restore -U studyroom --clean --if-exists -d "$adatbazis" \
    < "backups/<dátum>/$adatbazis.dump"
done
prod up -d
```

Új szerveren az első kitétel előtt másold a mentés `secrets` mappáját az
`/opt/studyroom` alá.

## 4.5 Ellenőrzés és hibakeresés

| Mit | Hogyan |
| --- | --- |
| Él-e az alkalmazás | `curl https://<domain>/healthz` → `ok` |
| Az adatbázist is eléri-e | `curl https://<domain>/readyz` → `ok` |
| Naplók | `prod logs -f app` (vagy `proxy`, `keycloak`, `db`) |
| Egy kérés naplósorai | a válasz `x-request-id` fejléce alapján: `prod logs app \| grep <azonosító>` |
| El nem küldött levelek | `prod exec db psql -U studyroom -c "SELECT kind, attempts, last_error FROM email_jobs WHERE sent_at IS NULL AND attempts > 0"` |
