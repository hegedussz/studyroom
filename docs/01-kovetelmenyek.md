# 1. Követelmények

## 1.1 Cél és hatókör

A StudyRoom célja, hogy a hallgatók egyszerűen, sorban állás és papír nélkül
foglalhassanak helyet az egyetem tanulószobáiban, a terem üzemeltetői pedig
lássák a kihasználtságot, és kezelni tudják a termeket.

**A hatókörön kívül esik:** fizetés, beléptetőrendszer (kártyaolvasó)
integráció, natív mobilalkalmazás. A felület reszponzív, így mobilon is
használható.

## 1.2 Szereplők

| Szereplő | Leírás |
| --- | --- |
| **Hallgató** | eduID-val vagy Google-fiókkal lép be, helyet foglal, lemond |
| **Adminisztrátor** | termeket, helyeket, nyitvatartást, foglalási szabályokat kezel; statisztikát lát |
| **eduID IdP** | külső rendszer: az intézmény SAML identitásszolgáltatója (eduID.hu föderáció) |
| **Google** | külső rendszer: OIDC identitásszolgáltató |
| **SMTP szerver** | külső rendszer: e-mailek kézbesítése |
| **Ütemező** | belső szereplő: emlékeztetőket küld, lejárt foglalásokat lezár |

```mermaid
flowchart LR
    H([Hallgató])
    A([Adminisztrátor])
    S([Ütemező])
    subgraph StudyRoom
        UC1(Bejelentkezés eduID / Google)
        UC2(Profil kiegészítése)
        UC3(Szabad helyek böngészése)
        UC4(Grafikus foglalás)
        UC5(Automatikus foglalás)
        UC6(Foglalás lemondása)
        UC7(Saját foglalások listája)
        UC8(Termek és helyek kezelése)
        UC9(Szabályok / nyitvatartás kezelése)
        UC10(Kihasználtsági statisztika)
        UC11(Emlékeztető küldése)
    end
    H --> UC1 & UC3 & UC4 & UC5 & UC6 & UC7
    UC1 -. include, ha nem eduID .-> UC2
    A --> UC1 & UC8 & UC9 & UC10
    S --> UC11
```

## 1.3 Felhasználói történetek

A történetek GitHub issue-ként kerülnek a backlogba (lásd
[03-github-munkafolyamat.md](03-github-munkafolyamat.md)). Prioritás: MoSCoW.

### Belépés és profil

| ID | Történet | Elfogadási feltételek | Prio |
| --- | --- | --- | --- |
| US-01 | Hallgatóként eduID-val szeretnék belépni, hogy ne kelljen külön jelszót megjegyeznem. | eduID gomb → intézményválasztó → visszatérés után bejelentkezett állapot; név, e-mail és Neptun-kód az IdP-től érkezik | Must |
| US-02 | Hallgatóként Google-fiókkal is be szeretnék tudni lépni, ha nincs eduID-m. | Google gomb → Google-belépés → visszatérés | Must |
| US-03 | Nem eduID-s belépés után a rendszer kérje be a hiányzó adataimat, és ezek nélkül ne engedjen foglalni. | Első belépéskor profilűrlap: teljes név, Neptun-kód (6 karakter, `[A-Z0-9]`), kar (nem kötelező), ÁSZF elfogadása; validációs hibák mezőnként jelennek meg | Must |
| US-04 | Felhasználóként ki szeretnék tudni lépni. | A session törlődik, a Keycloak-session is lezárul | Must |

### Foglalás

| ID | Történet | Elfogadási feltételek | Prio |
| --- | --- | --- | --- |
| US-10 | Hallgatóként látni szeretném, melyik teremben hány szabad hely van egy adott időpontban. | Dátum + kezdés + időtartam szűrő; termenként szabad/összes hely | Must |
| US-11 | Hallgatóként a terem alaprajzán szeretnék helyet választani. | SVG-alaprajz; a szabad, foglalt és kiválasztott hely eltérő színű; foglalt helyre nem lehet kattintani | Must |
| US-12 | Hallgatóként azt szeretném, hogy a rendszer válasszon nekem helyet a megadott igényeim szerint. | Igények: csendes zóna, konnektor, USB-töltő, RJ45-port, ablak mellett, terem; ha nincs pontos találat, a legjobb részleges találatot ajánlja fel | Should |
| US-13 | Hallgatóként le szeretném mondani a foglalásomat. | Kezdés előtt bármikor lemondható; a hely azonnal felszabadul | Must |
| US-14 | Hallgatóként látni szeretném az aktív és a korábbi foglalásaimat. | Két lista: közelgő / korábbi | Must |
| US-15 | Ne lehessen ugyanarra a helyre átfedő foglalás – egyszerre kattintó felhasználók esetén sem. | Adatbázisszintű garancia; a második kérés barátságos hibaüzenetet kap | Must |
| US-16 | Egy hallgatónak ne lehessen egyszerre két helye. | A felhasználó saját foglalásai nem fedhetik át egymást | Must |
| US-17 | Foglalásomat hozzá szeretném adni a naptáramhoz. | `.ics` csatolmány a visszaigazoló e-mailben | Could |

### Értesítések

| ID | Történet | Elfogadási feltételek | Prio |
| --- | --- | --- | --- |
| US-20 | Foglaláskor visszaigazoló e-mailt szeretnék kapni. | Tartalma: terem, hely, időpont, lemondási link | Must |
| US-21 | A foglalás kezdete előtt emlékeztetőt szeretnék kapni. | Alapértelmezetten 60 perccel előtte, a profilban állítható (ki / 15 / 60 / 1440 perc) | Must |
| US-22 | Lemondáskor is kapjak értesítést. | Lemondást visszaigazoló e-mail | Should |

### Adminisztráció

| ID | Történet | Elfogadási feltételek | Prio |
| --- | --- | --- | --- |
| US-30 | Adminként termet szeretnék létrehozni és szerkeszteni. | Név, épület, emelet, wifi, nyitvatartás; az alaprajz egérrel és billentyűzettel is megrajzolható | Must |
| US-31 | Adminként helyeket szeretnék elhelyezni az alaprajzon. | A helyek ugyanazon a rajzon vehetők fel és húzhatók; asztalonként megadható a helyek száma; címke, tulajdonságok (pl. konnektor, USB-töltő, RJ45-port) | Should |
| US-32 | Adminként hely/terem ideiglenesen lezárható legyen (pl. takarítás). | Lezárás időintervallumra; az érintett foglalók e-mailt kapnak | Could |
| US-33 | Adminként foglalási szabályokat szeretnék beállítani. | Max. időtartam, max. előre foglalás (nap), max. aktív foglalás/fő | Should |
| US-34 | Adminként kihasználtsági statisztikát szeretnék látni. | Terem × nap/óra hőtérkép | Could |

## 1.4 Üzleti szabályok (alapértelmezések)

A BR-2, BR-3 és BR-4 értéke az adminfelületen módosítható (US-33).

| Kód | Szabály | Alapérték |
| --- | --- | --- |
| BR-1 | A foglalás 30 perces rácsra illeszkedik | 30 perc |
| BR-2 | Egy foglalás maximális hossza | 4 óra |
| BR-3 | Maximum ennyi nappal előre lehet foglalni | 7 nap |
| BR-4 | Egy felhasználó aktív (jövőbeli) foglalásainak száma | max. 3 |
| BR-5 | Foglalás csak a terem nyitvatartásán belül lehetséges | – |
| BR-6 | Foglalni csak kitöltött profillal lehet | – |
| BR-7 | Egy helyre egy időben csak egy foglalás lehet | – |
| BR-8 | Egy felhasználónak egy időben csak egy foglalása lehet | – |

## 1.5 Nem-funkcionális követelmények

| Kód | Kategória | Követelmény |
| --- | --- | --- |
| NFR-1 | Teljesítmény | A foglalási kérés p95 válaszideje < 300 ms, 200 párhuzamos felhasználóig |
| NFR-2 | Konzisztencia | Kettős foglalás versenyhelyzetben sem jöhet létre (DB constraint) |
| NFR-3 | Biztonság | OIDC Authorization Code + PKCE; HttpOnly, Secure, SameSite=Lax session-süti; CSRF-védelem az űrlapokon |
| NFR-4 | Adatvédelem (GDPR) | Csak a szükséges személyes adatokat tároljuk; a fiók törölhető; a 6 hónapnál régebbi foglalásokat anonimizáljuk |
| NFR-5 | Hordozhatóság | Az egész rendszer `docker compose up` paranccsal elindul |
| NFR-6 | Megfigyelhetőség | Strukturált (JSON) naplók a `tracing` segítségével; `/healthz` és `/readyz` végpont |
| NFR-7 | Megbízhatóság | Az e-mail-küldés hibája nem akadályozza a foglalást; újrapróbálás exponenciális visszalépéssel |
| NFR-8 | Használhatóság | Reszponzív felület (≥ 360 px); WCAG 2.1 AA kontraszt; a grafikus foglalás billentyűzettel is használható |
| NFR-9 | Minőség | `cargo fmt`, `clippy -D warnings`, a domainlogikára ≥ 70% tesztlefedettség, minden PR-en CI |
| NFR-10 | Lokalizáció | Magyar felület; az időzóna Europe/Budapest, az adatbázis UTC-ben tárol |
