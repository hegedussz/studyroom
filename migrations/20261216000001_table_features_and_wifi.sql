-- US-31: USB-töltő és RJ45-port a helyeknél; US-30: wifi a teremben.
ALTER TABLE seats
    DROP CONSTRAINT seats_features_check,
    ADD CONSTRAINT seats_features_check CHECK (
        features <@ ARRAY['quiet', 'power', 'usb', 'ethernet', 'window', 'monitor', 'accessible']
    );

ALTER TABLE rooms ADD COLUMN wifi boolean NOT NULL DEFAULT false;
