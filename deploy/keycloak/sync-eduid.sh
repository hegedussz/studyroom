# A Keycloak-konténerben fut. A realm.json csak az első induláskor töltődik be,
# ezért az eduID később megadott vagy módosított adatait ez viszi át.
set -euo pipefail
config=$(mktemp)
trap 'rm -f "$config"' EXIT
kcadm() { /opt/keycloak/bin/kcadm.sh "$@" --config "$config"; }

export KC_CLI_PASSWORD=$KC_BOOTSTRAP_ADMIN_PASSWORD
kcadm config credentials --server "http://localhost:8080${KC_HTTP_RELATIVE_PATH:-}" \
  --realm master --user "$KC_BOOTSTRAP_ADMIN_USERNAME"

enabled=false
[ -z "$EDUID_SSO_URL" ] || enabled=true
kcadm update identity-provider/instances/eduid -r studyroom \
  -s "enabled=$enabled" \
  -s "config.idpEntityId=$EDUID_IDP_ENTITY_ID" \
  -s "config.singleSignOnServiceUrl=$EDUID_SSO_URL" \
  -s "config.singleLogoutServiceUrl=$EDUID_SLO_URL" \
  -s "config.metadataDescriptorUrl=$EDUID_METADATA_URL"
echo "eduID bekapcsolva: $enabled"
