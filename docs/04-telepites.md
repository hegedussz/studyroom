# 4. Éles telepítés

Egy szerveren, docker compose-zal fut minden: Caddy (HTTPS), az alkalmazás,
Keycloak és PostgreSQL. Kifelé csak a Caddy 80-as és 443-as portja nyílik.

## 4.1 Előfeltételek

- Linux szerver legalább 2 GB memóriával, Docker és a compose bővítmény (2.24 vagy újabb)
- A szerverre mutató domain; a 80-as és 443-as port elérhető az internetről
  (a Caddy így kér tanúsítványt)
- SMTP-hozzáférés
- eduID: az SP regisztrációja az intézményi föderációs adminisztrátornál. Az SP
  metaadata induláskor itt érhető el:
  `https://<domain>/kc/realms/studyroom/broker/eduid/endpoint/descriptor`

## 4.2 Első indítás

```bash
git clone https://github.com/hegedussz/studyroom.git && cd studyroom
cp .env.prod.example .env.prod && chmod 600 .env.prod
# .env.prod kitöltése; jelszavakhoz: openssl rand -hex 24

alias prod='docker compose --env-file .env.prod -f docker-compose.yml -f docker-compose.prod.yml'
prod up -d
prod ps
```

A titkoknak nincs alapértelmezésük: hiányzó értékkel a compose hibával leáll.
Ha a GHCR-csomag nem nyilvános, előbb `docker login ghcr.io` kell.

A Keycloak realm csak az első induláskor importálódik. Az `EDUID_*` és az
`OIDC_CLIENT_SECRET` későbbi módosítását ezért a Keycloakban is el kell végezni.
A Keycloak adminfelülete szándékosan nem érhető el kívülről; a szerveren a
`prod exec keycloak /opt/keycloak/bin/kcadm.sh` használható
(`--server http://localhost:8080/kc`).

Adminisztrátori jog adása belépés után:

```bash
prod exec db psql -U studyroom -c \
  "UPDATE users SET role = 'admin' WHERE lower(email) = lower('valaki@example.hu')"
```

## 4.3 Frissítés

```bash
# APP_VERSION átírása a .env.prod fájlban (pl. sha-1a2b3c4)
git pull && prod pull app && prod up -d
```

A migrációk induláskor automatikusan lefutnak, visszafelé nem. Frissítés előtt
ezért készíts mentést; visszaálláshoz a régi változat mellé azt kell betölteni.

## 4.4 Mentés

```bash
for adatbazis in studyroom keycloak; do
  prod exec -T db pg_dump -U studyroom -Fc "$adatbazis" > "$adatbazis-$(date +%F).dump"
done
```

A mentés személyes adatokat tartalmaz: titkosítva, a szerveren kívül tárold, és
korlátozott ideig őrizd meg (NFR-4).

## 4.5 Ellenőrzés és hibakeresés

| Mit | Hogyan |
| --- | --- |
| Él-e az alkalmazás | `curl https://<domain>/healthz` → `ok` |
| Naplók | `prod logs -f app` (vagy `proxy`, `keycloak`, `db`) |
| El nem küldött levelek | `prod exec db psql -U studyroom -c "SELECT kind, attempts, last_error FROM email_jobs WHERE sent_at IS NULL AND attempts > 0"` |
