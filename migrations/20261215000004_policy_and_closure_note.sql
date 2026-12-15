-- US-33: a foglalási szabályok egyetlen sora; az alapértékek a BR-2..4 szerint.
CREATE TABLE booking_policy (
    id             boolean PRIMARY KEY DEFAULT true CHECK (id),
    max_minutes    integer NOT NULL DEFAULT 240
        CHECK (max_minutes BETWEEN 30 AND 720 AND max_minutes % 30 = 0),
    max_days_ahead integer NOT NULL DEFAULT 7 CHECK (max_days_ahead BETWEEN 1 AND 90),
    max_active     integer NOT NULL DEFAULT 3 CHECK (max_active BETWEEN 1 AND 50)
);

INSERT INTO booking_policy DEFAULT VALUES;

-- US-32: a levélbe kerülő megjegyzés (a lezárás indoka); a lezárás később törölhető.
ALTER TABLE email_jobs ADD COLUMN note text;
