-- Alapséma – docs/02-architektura.md, 2.5. fejezet.

-- A GiST-kényszerekben az uuid egyenlőséghez kell (ADR-0003).
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE users (
    id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email                text NOT NULL,
    full_name            text NOT NULL,
    provider             text NOT NULL CHECK (provider IN ('eduid', 'google')),
    external_subject     text NOT NULL,
    neptun_code          text UNIQUE CHECK (neptun_code ~ '^[A-Z0-9]{6}$'),
    faculty              text,
    role                 text NOT NULL DEFAULT 'student' CHECK (role IN ('student', 'admin')),
    reminder_minutes     integer NOT NULL DEFAULT 60 CHECK (reminder_minutes >= 0), -- 0 = ki
    profile_completed_at timestamptz,
    created_at           timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, external_subject)
);

-- Az e-mail-cím kis- és nagybetűtől függetlenül egyedi.
CREATE UNIQUE INDEX users_email_key ON users (lower(email));

CREATE TABLE rooms (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name           text NOT NULL,
    building       text NOT NULL,
    floor          smallint NOT NULL,
    floor_plan_svg text NOT NULL DEFAULT '',
    active         boolean NOT NULL DEFAULT true
);

-- Naponta egy nyitvatartási sáv; ha egy napra nincs sor, a terem zárva van.
CREATE TABLE opening_hours (
    room_id uuid NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    weekday smallint NOT NULL CHECK (weekday BETWEEN 1 AND 7), -- ISO: 1 = hétfő
    opens   time NOT NULL,
    closes  time NOT NULL,
    PRIMARY KEY (room_id, weekday),
    CHECK (opens < closes)
);

CREATE TABLE seats (
    id       uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    room_id  uuid NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    label    text NOT NULL,
    x        real NOT NULL,
    y        real NOT NULL,
    features text[] NOT NULL DEFAULT '{}'
        CHECK (features <@ ARRAY['quiet', 'power', 'window', 'monitor', 'accessible']),
    active   boolean NOT NULL DEFAULT true,
    UNIQUE (room_id, label),
    UNIQUE (id, room_id) -- a closures összetett idegen kulcsához
);

CREATE TABLE closures (
    id      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    room_id uuid NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    seat_id uuid, -- NULL = az egész terem
    period  tstzrange NOT NULL,
    reason  text NOT NULL,
    -- A lezárt hely csak a megadott teremé lehet.
    FOREIGN KEY (seat_id, room_id) REFERENCES seats (id, room_id) ON DELETE CASCADE,
    CONSTRAINT closures_period_valid CHECK (
        NOT isempty(period) AND lower_inc(period) AND NOT upper_inc(period)
        AND NOT upper_inf(period)
    )
);

CREATE INDEX closures_room_period_idx ON closures USING gist (room_id, period);

CREATE TABLE reservations (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      uuid REFERENCES users (id) ON DELETE SET NULL, -- NULL = anonimizált (NFR-4)
    seat_id      uuid NOT NULL REFERENCES seats (id) ON DELETE RESTRICT,
    period       tstzrange NOT NULL,
    status       text NOT NULL DEFAULT 'confirmed'
        CHECK (status IN ('confirmed', 'cancelled', 'completed')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    cancelled_at timestamptz,
    -- Félig nyitott [kezdés, vég) intervallum: az egymást követő foglalások nem ütköznek.
    CONSTRAINT reservations_period_valid CHECK (
        NOT isempty(period) AND lower_inc(period) AND NOT upper_inc(period)
        AND NOT upper_inf(period)
    ),
    CONSTRAINT reservations_cancelled_at_valid CHECK (
        (status = 'cancelled') = (cancelled_at IS NOT NULL)
    ),
    -- Gazdátlan foglalás nem tarthat helyet: fióktörlés előtt le kell mondani.
    CONSTRAINT reservations_confirmed_has_user CHECK (
        status <> 'confirmed' OR user_id IS NOT NULL
    ),
    -- BR-7: egy helyre egy időben csak egy foglalás.
    CONSTRAINT no_seat_overlap
        EXCLUDE USING gist (seat_id WITH =, period WITH &&) WHERE (status = 'confirmed'),
    -- BR-8: egy felhasználónak egy időben csak egy foglalása.
    CONSTRAINT no_user_overlap
        EXCLUDE USING gist (user_id WITH =, period WITH &&) WHERE (status = 'confirmed')
);

CREATE INDEX reservations_user_idx ON reservations (user_id);

-- Transactional outbox (ADR-0008).
CREATE TABLE email_jobs (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id        uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    reservation_id uuid REFERENCES reservations (id) ON DELETE CASCADE,
    kind           text NOT NULL
        CHECK (kind IN ('confirmation', 'reminder', 'cancellation', 'closure')),
    send_at        timestamptz NOT NULL DEFAULT now(),
    sent_at        timestamptz,
    attempts       integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_error     text
);

CREATE INDEX email_jobs_pending_idx ON email_jobs (send_at) WHERE sent_at IS NULL;
CREATE INDEX email_jobs_user_idx ON email_jobs (user_id);
CREATE INDEX email_jobs_reservation_idx ON email_jobs (reservation_id);
