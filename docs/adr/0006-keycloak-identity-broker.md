# ADR-0006: Keycloak identity broker (eduID SAML + Google OIDC)

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

Két belépési mód kell: **eduID** és **Google**. A magyar eduID föderáció
(eduID.hu, eduGAIN) **SAML 2.0**-alapú (Shibboleth IdP-k, discovery
szolgáltatás, metaadat-aláírás). A Google **OIDC**-t használ. A Rust
ökoszisztémában a SAML SP-támogatás gyenge, és nehéz karbantartani
(XML-aláírás, metaadat-frissítés).

## Döntési szempontok

- Biztonság (ne mi implementáljuk az XML-DSig ellenőrzést)
- Egyetlen protokoll az alkalmazás felé
- Föderációs követelmények (metaadat, attribútum-leképezés: `eduPersonPrincipalName`, `mail`, `displayName`, `cn`)
- Konténerben futtatható legyen, és a konfigurációja verziókezelhető

## Megfontolt lehetőségek

1. SAML SP közvetlenül Rustban (`samael` crate) + Google OIDC (`openidconnect`)
2. **Keycloak mint identity broker** (SAML IdP-k + Google → OIDC)
3. SATOSA proxy
4. Shibboleth SP + Apache/nginx modul a konténer előtt

## Döntés

**Keycloak 26**, `studyroom` realm:

- *Identity Providers*: `eduid` (SAML, a föderációs metaadat-URL-lel) és `google` (OIDC).
- *Mappers*: az eduID-attribútumokat felhasználói attribútumokká, majd `id_token` claimekké képezzük le (`idp`, `neptun`, `display_name`).
  Az intézmény által átadott attribútumok:

  | Attribútum | OID | Felhasználás |
  | --- | --- | --- |
  | `cn` | `urn:oid:2.5.4.3` | Neptun-kód |
  | `displayName` | `urn:oid:2.16.840.1.113730.3.1.241` | teljes név |
  | `eduPersonPrincipalName` | `urn:oid:1.3.6.1.4.1.5923.1.1.1.6` | azonosító |
  | `givenName` | `urn:oid:2.5.4.42` | keresztnév (Keycloak) |
  | `mail` | `urn:oid:0.9.2342.19200300.100.1.3` | e-mail-cím |
  | `sn` | `urn:oid:2.5.4.4` | vezetéknév (Keycloak) |

- Az alkalmazás egyetlen OIDC kliens (`studyroom-app`, confidential, PKCE);
  a `kc_idp_hint` paraméterrel közvetlenül a kiválasztott IdP-re irányítunk, a Keycloak saját bejelentkező oldala nem jelenik meg.
- A realm konfigurációja `deploy/keycloak/realm.json`-ként verziókövetett, és induláskor importálódik.

Fejlesztéskor az eduID-t egy **mock SAML IdP** helyettesíti, mert a valódi
föderációs regisztráció intézményi ügyintézést igényel. Ez ugyanabban a
Keycloakban egy második realm (`deploy/keycloak/dev/mock-eduid-realm.json`),
így nem kell hozzá külön konténer; az eduID attribútumneveivel (OID) és aláírt
válaszokkal működik. Csak a `docker-compose.override.yml` tölti be, élesben nincs jelen.

## Következmények

- ✅ Az alkalmazás csak OIDC-t ismer → egyszerű, jól tesztelhető kód.
- ✅ Bevált, auditált SAML-implementáció.
- ✅ Új IdP (pl. Microsoft) felvétele kódváltoztatás nélkül megoldható.
- ⚠️ Az intézményválasztó (discovery) a mockban nem próbálható ki, az éles csatlakozáskor kell beállítani.
- ⚠️ Plusz egy nehéz (JVM-alapú, ~500 MB RAM) konténer.
- ⚠️ Az éles eduID-csatlakozáshoz SP-regisztráció kell az intézményi föderációs adminnál.
