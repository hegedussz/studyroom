# A foglalás állapotgépe

```mermaid
stateDiagram-v2
    [*] --> confirmed : reserve() sikeres
    confirmed --> cancelled : cancel(), a kezdés előtt (felhasználó)
    confirmed --> cancelled : close(), a foglalás vége előtt (adminisztrátor)
    confirmed --> cancelled : fióktörlés, a foglalás vége előtt
    confirmed --> completed : maintenance, a foglalás vége után (óránként)
    cancelled --> [*]
    completed --> [*]
```

- A lezárás a már elkezdődött foglalást is törli, a felhasználó ezt nem mondhatja le.
- Csak a `confirmed` foglalás tart helyet: az `EXCLUDE` kényszerek is csak erre
  vonatkoznak ([adatmodell](04-adatmodell.md)).
- A karbantartás óránként fut, ezért egy lejárt foglalás rövid ideig még
  `confirmed`; a felület a vége után már „Teljesült” állapotot mutat.
- Hat hónappal a vége után a foglalás elveszti a felhasználóját (NFR-4); az
  állapota nem változik.
