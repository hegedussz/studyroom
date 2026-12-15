# A Keycloak-konténerben fut. A realm.json csak az első induláskor töltődik be,
# ezért az eduID és a Google beállításait minden kitételkor ez viszi át.
# Fejlesztéskor: docker compose exec -T keycloak bash -s < deploy/keycloak/sync-idps.sh
set -euo pipefail
config=$(mktemp)
trap 'rm -f "$config"' EXIT
kcadm() { /opt/keycloak/bin/kcadm.sh "$@" --config "$config"; }
idps=identity-provider/instances

export KC_CLI_PASSWORD=$KC_BOOTSTRAP_ADMIN_PASSWORD
kcadm config credentials --server "http://localhost:8080${KC_HTTP_RELATIVE_PATH:-}" \
  --realm master --user "$KC_BOOTSTRAP_ADMIN_USERNAME"

enabled=false
[ -z "$EDUID_SSO_URL" ] || enabled=true
kcadm update "$idps/eduid" -r studyroom \
  -s "enabled=$enabled" \
  -s "config.idpEntityId=$EDUID_IDP_ENTITY_ID" \
  -s "config.singleSignOnServiceUrl=$EDUID_SSO_URL" \
  -s "config.singleLogoutServiceUrl=$EDUID_SLO_URL" \
  -s "config.metadataDescriptorUrl=$EDUID_METADATA_URL"
echo "eduID bekapcsolva: $enabled"

exists=false
aliases=$(kcadm get "$idps" -r studyroom --fields alias --format csv --noquotes)
if grep -qx google <<< "$aliases"; then exists=true; fi

if [ -z "${GOOGLE_CLIENT_ID:-}" ]; then
  [ "$exists" = false ] || kcadm update "$idps/google" -r studyroom -s enabled=false
  echo "Google bekapcsolva: false"
  exit 0
fi

# A titok a szabványos bemeneten megy át, így a folyamatlistában nem látszik.
google() {
  cat << JSON
{
  "alias": "google",
  "displayName": "Google",
  "providerId": "google",
  "enabled": true,
  "trustEmail": true,
  "firstBrokerLoginFlowAlias": "first broker login",
  "config": {
    "clientId": "$GOOGLE_CLIENT_ID",
    "clientSecret": "$GOOGLE_CLIENT_SECRET",
    "defaultScope": "openid profile email",
    "prompt": "select_account",
    "syncMode": "IMPORT"
  }
}
JSON
}
if [ "$exists" = true ]; then
  google | kcadm update "$idps/google" -r studyroom -f -
else
  google | kcadm create "$idps" -r studyroom -f -
fi
mappers=$(kcadm get "$idps/google/mappers" -r studyroom --fields name --format csv --noquotes)
if ! grep -qx displayName <<< "$mappers"; then
  # A Google `name` mezője a felhasználó saját névsorrendjét követi.
  kcadm create "$idps/google/mappers" -r studyroom -f - << 'JSON'
{
  "name": "displayName",
  "identityProviderAlias": "google",
  "identityProviderMapper": "google-user-attribute-mapper",
  "config": { "syncMode": "INHERIT", "jsonField": "name", "userAttribute": "displayName" }
}
JSON
fi
echo "Google bekapcsolva: true"
