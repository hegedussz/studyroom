-- Mintatermek fejlesztéshez és bemutatóhoz (a prototípus termei).

WITH room AS (
    INSERT INTO rooms (name, building, floor, wifi, floor_plan_svg)
    VALUES ('K-101 Csendes tanulószoba', 'K épület', 1, true,
            '<rect x="10" y="10" width="700" height="380" rx="6" class="wall"/><line x1="10" y1="40" x2="10" y2="360" class="window"/><text x="22" y="30">ablakok</text><text x="608" y="380">bejárat</text><rect x="40" y="195" width="660" height="168" class="zone"/><text x="620" y="356">csendes zóna</text>')
    RETURNING id
), hours AS (
    INSERT INTO opening_hours (room_id, weekday, opens, closes)
    SELECT id, weekday, '07:00', '22:00' FROM room, generate_series(1, 7) AS weekday
)
INSERT INTO seats (room_id, label, x, y, features)
SELECT id, label, x, y, features::text[] FROM room, (VALUES
    ('A1', 90, 70, '{window,power}'),
    ('A2', 185, 70, '{}'),
    ('A3', 280, 70, '{power}'),
    ('A4', 415, 70, '{power}'),
    ('A5', 510, 70, '{}'),
    ('A6', 605, 70, '{power}'),
    ('B1', 90, 150, '{window,power}'),
    ('B2', 185, 150, '{}'),
    ('B3', 280, 150, '{power}'),
    ('B4', 415, 150, '{power}'),
    ('B5', 510, 150, '{}'),
    ('B6', 605, 150, '{power}'),
    ('C1', 90, 230, '{window,power,quiet}'),
    ('C2', 185, 230, '{quiet}'),
    ('C3', 280, 230, '{power,quiet}'),
    ('C4', 415, 230, '{power,quiet}'),
    ('C5', 510, 230, '{quiet}'),
    ('C6', 605, 230, '{power,quiet}'),
    ('D1', 90, 310, '{window,power,quiet}'),
    ('D2', 185, 310, '{quiet}'),
    ('D3', 280, 310, '{power,quiet}'),
    ('D4', 415, 310, '{power,quiet}'),
    ('D5', 510, 310, '{quiet}'),
    ('D6', 605, 310, '{power,quiet}')
) AS s (label, x, y, features);

WITH room AS (
    INSERT INTO rooms (name, building, floor, wifi, floor_plan_svg)
    VALUES ('K-205 Közösségi tér', 'K épület', 2, true,
            '<rect x="10" y="10" width="700" height="380" rx="6" class="wall"/><line x1="10" y1="40" x2="10" y2="360" class="window"/><text x="22" y="30">ablakok</text><text x="608" y="380">bejárat</text><rect x="125" y="88" width="50" height="44" rx="6" class="table"/><rect x="425" y="88" width="50" height="44" rx="6" class="table"/><rect x="125" y="258" width="50" height="44" rx="6" class="table"/><rect x="425" y="258" width="50" height="44" rx="6" class="table"/>')
    RETURNING id
), hours AS (
    INSERT INTO opening_hours (room_id, weekday, opens, closes)
    SELECT id, weekday, '08:00', '20:00' FROM room, generate_series(1, 7) AS weekday
)
INSERT INTO seats (room_id, label, x, y, features)
SELECT id, label, x, y, features::text[] FROM room, (VALUES
    ('S1-1', 105, 75, '{window,power}'),
    ('S1-2', 195, 75, '{power}'),
    ('S1-3', 105, 145, '{window}'),
    ('S1-4', 195, 145, '{}'),
    ('S2-1', 405, 75, '{power}'),
    ('S2-2', 495, 75, '{power}'),
    ('S2-3', 405, 145, '{}'),
    ('S2-4', 495, 145, '{}'),
    ('S3-1', 105, 245, '{window,power}'),
    ('S3-2', 195, 245, '{power}'),
    ('S3-3', 105, 315, '{window}'),
    ('S3-4', 195, 315, '{}'),
    ('S4-1', 405, 245, '{power}'),
    ('S4-2', 495, 245, '{power}'),
    ('S4-3', 405, 315, '{}'),
    ('S4-4', 495, 315, '{}')
) AS s (label, x, y, features);

WITH room AS (
    INSERT INTO rooms (name, building, floor, wifi, floor_plan_svg)
    VALUES ('Q-B12 Könyvtári olvasó', 'Q épület', -1, true,
            '<rect x="10" y="10" width="700" height="380" rx="6" class="wall"/><line x1="10" y1="40" x2="10" y2="360" class="window"/><text x="22" y="30">ablakok</text><text x="608" y="380">bejárat</text><rect x="55" y="110" width="600" height="20" rx="4" class="table"/><rect x="55" y="250" width="600" height="20" rx="4" class="table"/>')
    RETURNING id
), hours AS (
    INSERT INTO opening_hours (room_id, weekday, opens, closes)
    SELECT id, weekday, '08:00', '22:00' FROM room, generate_series(1, 7) AS weekday
)
INSERT INTO seats (room_id, label, x, y, features)
SELECT id, label, x, y, features::text[] FROM room, (VALUES
    ('L1', 80, 120, '{quiet,window}'),
    ('L2', 158, 120, '{quiet,power,window}'),
    ('L3', 236, 120, '{quiet,window}'),
    ('L4', 314, 120, '{quiet,power,window}'),
    ('L5', 392, 120, '{quiet,window}'),
    ('L6', 470, 120, '{quiet,power,window}'),
    ('L7', 548, 120, '{quiet,window}'),
    ('L8', 626, 120, '{quiet,power,window}'),
    ('L9', 80, 260, '{quiet}'),
    ('L10', 158, 260, '{quiet,power}'),
    ('L11', 236, 260, '{quiet}'),
    ('L12', 314, 260, '{quiet,power}'),
    ('L13', 392, 260, '{quiet}'),
    ('L14', 470, 260, '{quiet,power}'),
    ('L15', 548, 260, '{quiet}'),
    ('L16', 626, 260, '{quiet,power}')
) AS s (label, x, y, features);
