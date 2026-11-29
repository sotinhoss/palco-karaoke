use rusqlite::{params, Connection, Result};
use std::path::Path;

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS buttons (
                action INTEGER PRIMARY KEY CHECK(action BETWEEN 0 AND 7),
                code INTEGER UNIQUE NOT NULL CHECK(code BETWEEN 0 AND 65535)
            );
            CREATE TABLE IF NOT EXISTS preferences (key TEXT PRIMARY KEY, enabled INTEGER NOT NULL);",
        )?;
        Ok(Self(db))
    }

    pub fn preference(&self, key: &str) -> Result<bool> {
        self.0.query_row(
            "SELECT COALESCE((SELECT enabled FROM preferences WHERE key = ?1), 1)",
            [key],
            |row| row.get(0),
        )
    }

    pub fn set_preference(&self, key: &str, enabled: bool) -> Result<()> {
        self.0.execute(
            "INSERT INTO preferences VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET enabled = excluded.enabled",
            params![key, enabled],
        )?;
        Ok(())
    }

    pub fn mapping(&self) -> Result<Option<[u16; 8]>> {
        let mut stmt = self.0.prepare("SELECT code FROM buttons ORDER BY action")?;
        let codes = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<u16>>>()?;
        Ok(codes.try_into().ok())
    }

    pub fn save(&mut self, codes: [u16; 8]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM buttons", [])?;
        for (i, code) in codes.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO buttons VALUES (?1, ?2)",
                params![i as i64, code],
            )?;
        }
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_replacement_preserves_existing_mapping() -> Result<()> {
        let mut db = Store::open(Path::new(":memory:"))?;
        let original = [4, 6, 8, 1, 9, 12, 15, 17];
        assert_eq!(db.mapping()?, None);
        db.save(original)?;
        assert!(db.save([7; 8]).is_err());
        assert_eq!(db.mapping()?, Some(original));
        Ok(())
    }
}

impl Store {
    pub fn queue(&self) -> Result<Vec<String>> {
        self.0.execute_batch(
            "CREATE TABLE IF NOT EXISTS queue (position INTEGER PRIMARY KEY, path TEXT NOT NULL)",
        )?;
        let mut stmt = self.0.prepare("SELECT path FROM queue ORDER BY position")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    pub fn save_queue(&mut self, queue: &[String]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM queue", [])?;
        for (index, path) in queue.iter().enumerate() {
            tx.execute(
                "INSERT INTO queue VALUES (?1, ?2)",
                params![index as i64, path],
            )?;
        }
        tx.commit()
    }

    pub fn record(&self, path: &str, mode: usize, score: u32) -> Result<u32> {
        self.0.execute_batch("CREATE TABLE IF NOT EXISTS records (
            path TEXT NOT NULL, mode INTEGER NOT NULL, score INTEGER NOT NULL, PRIMARY KEY(path,mode))")?;
        self.0.execute("INSERT INTO records VALUES(?1,?2,?3) ON CONFLICT(path,mode) DO UPDATE SET score=max(score,excluded.score)",
            params![path, mode as i64, score])?;
        self.0.query_row(
            "SELECT score FROM records WHERE path=?1 AND mode=?2",
            params![path, mode as i64],
            |row| row.get(0),
        )
    }
}
