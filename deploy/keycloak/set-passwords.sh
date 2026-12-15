# A Keycloak-konténerben fut; a rotate.sh elé írja: PASSWORDS, ADMIN, CLIENT.
set -euo pipefail
config=$(mktemp)
trap 'rm -f "$config"' EXIT
kcadm() { /opt/keycloak/bin/kcadm.sh "$@" --config "$config"; }
id() { kcadm get "$@" --fields id --format csv --noquotes; }

logged_in=
for password in "${PASSWORDS[@]}"; do
  if KC_CLI_PASSWORD=$password kcadm config credentials --realm master \
    --server "http://localhost:8080${KC_HTTP_RELATIVE_PATH:-}" \
    --user "$KC_BOOTSTRAP_ADMIN_USERNAME" 2> /dev/null; then
    logged_in=1
    break
  fi
done
[ -n "$logged_in" ] || { echo "Egyik Keycloak-jelszó sem érvényes." >&2; exit 1; }

client=$(id clients -r studyroom -q clientId=studyroom-app)
user=$(id users -r master -q "username=$KC_BOOTSTRAP_ADMIN_USERNAME" -q exact=true)
printf '{"secret":"%s"}' "$CLIENT" | kcadm update "clients/$client" -r studyroom -m -f -
printf '{"type":"password","temporary":false,"value":"%s"}' "$ADMIN" |
  kcadm update "users/$user/reset-password" -r master -n -f -
