# Telepítési nézet

```mermaid
flowchart LR
    subgraph dev["Fejlesztői gép"]
        direction TB
        dc["docker compose<br/>(app, db, keycloak, mailpit)"]
    end

    subgraph gh["GitHub"]
        repo["Repository"]
        actions["GitHub Actions<br/>fmt · clippy · test · build"]
        ghcr["GHCR<br/>ghcr.io/&lt;user&gt;/studyroom:tag"]
    end

    subgraph prod["Szerver (VPS / egyetemi VM)"]
        direction TB
        caddy["caddy :443"]
        app2["app"]
        kc2["keycloak"]
        pg[("postgres<br/>volume: pgdata")]
        caddy --> app2 & kc2
        app2 --> pg
        kc2 --> pg
    end

    dev -- "git push / PR" --> repo --> actions -- "docker push (main, tag)" --> ghcr
    ghcr -- "image" --> prod
    actions -- "Deploy: jóváhagyás után Ansible SSH-n" --> prod
```

A lépések és a beállítások: [04-telepites.md](../04-telepites.md), a döntés indoklása: [ADR-0012](../adr/0012-automatikus-elesites.md).
