fn main() {
    // A `sqlx::migrate!` a binárisba fordítja a migrációkat; új .sql fájlnál újra kell fordítani.
    println!("cargo:rerun-if-changed=migrations");
}
