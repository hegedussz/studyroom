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
- Föderációs követelmények (metaadat, attribútum-leképezés: `eduPersonPrincipalName`, `mail`, `displayName`, `schacPersonalUniqueCode`)
- Konténerben futtatható legyen, és a konfigurációja verziókezelhető

## Megfontolt lehetőségek

1. SAML SP közvetlenül Rustban (`samael` crate) + Google OIDC (`openidconnect`)
2. **Keycloak mint identity broker** (SAML IdP-k + Google → OIDC)
3. SATOSA proxy
4. Shibboleth SP + Apache/nginx modul a konténer előtt

## Döntés

**Keycloak 26**, `studyroom` realm:

- *Identity Providers*: `eduid` (SAML, a föderációs metaadat-URL-lel) és `google` (OIDC).
- *Mappers*: az eduID-attribútumokat felhasználói attribútumokká, majd `id_token` claimekké képezzük le (`idp`, `neptun`, `affiliation`).
- Az alkalmazás egyetlen OIDC kliens (`studyroom-app`, confidential, PKCE);
  a `kc_idp_hint` paraméterrel közvetlenül a kiválasztott IdP-re irányítunk, a Keycloak saját bejelentkező oldala nem jelenik meg.
- A realm konfigurációja `deploy/keycloak/realm.json`-ként verziókövetett, és induláskor importálódik.

Fejlesztéskor az eduID helyett egy **mock SAML IdP** konténer
(`kristophjunge/test-saml-idp` vagy SimpleSAMLphp) használható, mert a valódi
föderációs regisztráció intézményi ügyintézést igényel.

## Következmények

- ✅ Az alkalmazás csak OIDC-t ismer → egyszerű, jól tesztelhető kód.
- ✅ Bevált, auditált SAML-implementáció.
- ✅ Új IdP (pl. Microsoft) felvétele kódváltoztatás nélkül megoldható.
- ⚠️ Plusz egy nehéz (JVM-alapú, ~500 MB RAM) konténer.
- ⚠️ Az éles eduID-csatlakozáshoz SP-regisztráció kell az intézményi föderációs adminnál.
