# Keresztmetszeti szempontok

| Terület | Megoldás |
| --- | --- |
| Konfiguráció | 12-factor: környezeti változók (`DATABASE_URL`, `OIDC_ISSUER`, `OIDC_INTERNAL_URL`, `OIDC_CLIENT_ID/SECRET`, `SMTP_URL`, `MAIL_FROM`, `BASE_URL`, `LOGIN_PROVIDERS`); `.env.example` a repóban |
| Hibakezelés | `thiserror` domainhibák → `IntoResponse` leképezés; felhasználóbarát hibaoldalak |
| Naplózás | `tracing` + `tracing-subscriber`, élesben JSON (`LOG_FORMAT=json`), fejlesztéskor szöveg; kérésenkénti azonosító a naplóban és az `x-request-id` fejlécben |
| Migrációk | `sqlx migrate`, induláskor automatikusan lefut |
| Időkezelés | `time` crate, DB-ben `timestamptz` (UTC), megjelenítés Europe/Budapest zónában |
| Biztonság | CSRF-védelem a `Sec-Fetch-Site`/`Origin` fejléc alapján (`tower-http`), szigorú CSP (Caddy), `SameSite=Lax` süti, admin végpontok szerepkör-ellenőrzéssel, az alaprajz SVG-je mentéskor fehérlistával szűrve, felhasználónként percenként legfeljebb 10 foglalási kérés (`booking::limit`, a processz memóriájában; efölött 429) |
| Tesztelés | Egységtesztek (szabályok, helyválasztás, alaprajz, időkezelés, statisztika); integrációs tesztek valódi PostgreSQL-lel (`sqlx::test`, CI service container); böngészős teszt az alaprajz-szerkesztőre és a megjelenésre (Playwright); az elkészült image próbaindítása a CI-ban |

## HTTP végpontok

| Metódus | Útvonal | Leírás | Jogosultság |
| --- | --- | --- | --- |
| GET | `/` | Kezdőlap / bejelentkezés | nyilvános |
| GET | `/login?idp=` | OIDC flow indítása | nyilvános |
| GET | `/auth/callback` | OIDC visszahívás | nyilvános |
| POST | `/logout` | Kilépés | belépett |
| GET/POST | `/profile/complete` | Adatbekérő | belépett |
| GET/POST | `/profile` | Profil, emlékeztető beállítása | belépett |
| GET/POST | `/profile/delete` | Saját fiók törlése, megerősítéssel | belépett |
| GET | `/book` | Foglalás: szűrő, teremlista, alaprajz, automatikus javaslat (`auto=go`) | teljes profil |
| POST | `/reservations` | Foglalás létrehozása | teljes profil |
| GET | `/reservations` | Saját foglalások | teljes profil |
| GET | `/reservations/{id}` | Egy foglalás visszaigazoló oldala | tulajdonos |
| POST | `/reservations/{id}/cancel` | Lemondás | tulajdonos |
| GET | `/reservations/{id}/foglalas.ics` | Naptárfájl | tulajdonos |
| * | `/admin/**` | Termek, helyek, lezárások, szabályok, statisztika | admin |
| GET | `/healthz` | Él a folyamat | nyilvános |
| GET | `/readyz` | Az adatbázis is elérhető; a Docker és az élesítés ezt figyeli | nyilvános |
