# Use Case diagram

A [felhasználói történetek](../01-kovetelmenyek.md#13-felhasználói-történetek)
szereplőnként. A szaggatott keretű elemek tervezettek, még nem készültek el.

## Hallgató – belépés és profil

```mermaid
flowchart LR
    H([Hallgató])
    E([eduID / Google])
    subgraph StudyRoom
        UC1(Belépés eduID-val vagy Google-fiókkal<br/>US-01, US-02)
        UC5(Helyi belépés e-mail-címmel<br/>US-05, tervezett)
        UC3(Profil és emlékeztető beállítása<br/>US-21)
        UC4(Kijelentkezés<br/>US-04)
        UC6(Saját fiók törlése<br/>NFR-4)
        UC2(Hiányzó adatok megadása<br/>US-03)
    end
    H --> UC1 & UC3 & UC4 & UC6
    H -.-> UC5
    UC1 --- E
    UC1 & UC5 -. "kiterjeszti, ha hiányos a profil" .- UC2

    classDef planned stroke-dasharray:6 4
    class UC5 planned
```

## Hallgató – foglalás

```mermaid
flowchart LR
    H([Hallgató])
    subgraph StudyRoom
        UC11(Foglalás alaprajzon<br/>US-11, US-15, US-16)
        UC12(Automatikus helyválasztás<br/>US-12)
        UC13(Foglalás lemondása<br/>US-13)
        UC14(Saját foglalások listája<br/>US-14)
        UC17(Naptárfájl letöltése<br/>US-17)
        UC10(Szabad helyek böngészése<br/>US-10)
    end
    H --> UC11 & UC12 & UC10 & UC13 & UC14 & UC17
    UC11 & UC12 -. "«include»" .-> UC10
```

## Adminisztrátor

```mermaid
flowchart LR
    A([Adminisztrátor])
    subgraph StudyRoom
        UC30(Termek és nyitvatartás kezelése<br/>US-30)
        UC31(Alaprajz és helyek szerkesztése<br/>US-30, US-31)
        UC32(Terem vagy hely lezárása<br/>US-32)
        UC33(Foglalási szabályok beállítása<br/>US-33)
        UC34(Kihasználtsági statisztika<br/>US-34)
        UC35(Jogosultságok kezelése<br/>US-35, tervezett)
    end
    A --> UC30 & UC31 & UC32 & UC33 & UC34
    A -.-> UC35

    classDef planned stroke-dasharray:6 4
    class UC35 planned
```

## Ütemező

```mermaid
flowchart LR
    S([Ütemező])
    M([SMTP szerver])
    subgraph StudyRoom
        UC20(Visszaigazolás, lemondási és lezárási értesítés<br/>US-17, US-20, US-22, US-32)
        UC21(Emlékeztető küldése<br/>US-21)
        UC22(Lejárt foglalások lezárása, anonimizálás<br/>NFR-4)
    end
    S --> UC20 & UC21 & UC22
    UC20 & UC21 --- M
```

## Megjegyzések

- Az **adminisztrátor** egyben hallgató is: a belépés és a foglalás funkcióit ő is
  eléri, ezek a nyilak az áttekinthetőség miatt maradtak ki.
- Az **ütemező** az alkalmazáson belüli két háttérfolyamat: a levélküldő (30
  másodpercenként) és a karbantartás (óránként).
- A foglalás, a lemondás és a lezárás a leveleket csak sorba állítja; a küldés
  az ütemező feladata ([ADR-0008](../adr/0008-email-outbox.md)).
- Tervezett: helyi belépés ([#59](https://github.com/hegedussz/studyroom/issues/59))
  és jogosultságkezelés ([#58](https://github.com/hegedussz/studyroom/issues/58)).
  Az eduID-belépés kész, de élesben még nincs bekapcsolva
  ([#9](https://github.com/hegedussz/studyroom/issues/9)).
