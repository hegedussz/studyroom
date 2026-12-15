-- Igaz, ha a Neptun-kódot az intézmény adta át (eduID), nem a felhasználó írta be.
ALTER TABLE users
    ADD COLUMN neptun_verified boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT users_neptun_verified_valid
        CHECK (NOT neptun_verified OR neptun_code IS NOT NULL);

UPDATE users SET neptun_verified = true
WHERE provider = 'eduid' AND neptun_code IS NOT NULL;
