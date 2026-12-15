-- Bejelentkezési munkamenetek; a tower-sessions-sqlx-store várt sémája.
CREATE TABLE sessions (
    id          text PRIMARY KEY,
    data        bytea NOT NULL,
    expiry_date timestamptz NOT NULL
);

CREATE INDEX sessions_expiry_date_idx ON sessions (expiry_date);
