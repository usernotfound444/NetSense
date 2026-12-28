use super::{now, Point};
use rusqlite::{params, Connection};
use serde::Serialize;

pub fn migrate(db: &mut Connection) -> Result<(), String> {
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM migrations WHERE version=3)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !exists {
        let tx = db.transaction().map_err(|e| e.to_string())?;
        tx.execute_batch("ALTER TABLE samples ADD COLUMN gateway_latency REAL;
        ALTER TABLE samples ADD COLUMN target TEXT;
        ALTER TABLE samples ADD COLUMN attempted INTEGER;
        ALTER TABLE samples ADD COLUMN rx_delta INTEGER;
        ALTER TABLE samples ADD COLUMN tx_delta INTEGER;
        CREATE TABLE rollups(time INTEGER NOT NULL, adapter TEXT NOT NULL, target TEXT NOT NULL,
          down_sum REAL NOT NULL, down_n INTEGER NOT NULL, up_sum REAL NOT NULL, up_n INTEGER NOT NULL,
          latency_sum REAL NOT NULL, latency_n INTEGER NOT NULL, rx INTEGER NOT NULL, tx INTEGER NOT NULL,
          n INTEGER NOT NULL, PRIMARY KEY(time,adapter,target));
        CREATE TABLE profiles(name TEXT PRIMARY KEY, value TEXT NOT NULL);
        ALTER TABLE sessions ADD COLUMN target TEXT;
        ALTER TABLE sessions ADD COLUMN summary TEXT;
        INSERT INTO migrations VALUES(3);").map_err(|e|e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    db.execute_batch("CREATE TABLE IF NOT EXISTS diagnostic_results(time INTEGER NOT NULL,kind TEXT NOT NULL,value TEXT NOT NULL);
      CREATE INDEX IF NOT EXISTS diagnostic_results_time ON diagnostic_results(time);
      INSERT OR IGNORE INTO migrations VALUES(4);").map_err(|e|e.to_string())
}
pub fn write_samples(db: &mut Connection, points: &[Point]) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    {
        let mut q=tx.prepare_cached("INSERT INTO samples(time,adapter,down,up,latency,received,sent,gateway_latency,target,attempted,rx_delta,tx_delta) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)").map_err(|e|e.to_string())?;
        for p in points {
            q.execute(params![
                p.time,
                p.adapter,
                p.down,
                p.up,
                p.latency,
                p.received,
                p.sent,
                p.gateway_latency,
                p.target,
                p.probe_attempted,
                p.rx_delta,
                p.tx_delta
            ])
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}
pub fn maintain(db: &mut Connection, days: u64, max_mb: u64) -> Result<(), String> {
    let roll_before = now().saturating_sub(86_400_000) / 60_000 * 60_000;
    let delete_before = now().saturating_sub(days.saturating_mul(86_400_000));
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute("INSERT OR REPLACE INTO rollups
      SELECT (time/60000)*60000, adapter, COALESCE(target,''),
        COALESCE(SUM(down),0),COUNT(down),COALESCE(SUM(up),0),COUNT(up),
        COALESCE(SUM(latency),0),COUNT(latency),COALESCE(SUM(rx_delta),0),COALESCE(SUM(tx_delta),0),COUNT(*)
      FROM samples WHERE time < ?1 GROUP BY (time/60000),adapter,COALESCE(target,'')",[roll_before]).map_err(|e|e.to_string())?;
    tx.execute("DELETE FROM samples WHERE time < ?1", [roll_before])
        .map_err(|e| e.to_string())?;
    for table in [
        "samples",
        "rollups",
        "events",
        "speed_results",
        "diagnostic_results",
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE time < ?1"),
            [delete_before],
        )
        .map_err(|e| e.to_string())?;
    }
    for _ in 0..20 {
        let used:u64=tx.query_row("SELECT (page_count-freelist_count)*page_size FROM pragma_page_count(),pragma_freelist_count(),pragma_page_size()",[],|r|r.get(0)).map_err(|e|e.to_string())?;
        if used <= max_mb.saturating_mul(1_000_000) {
            break;
        }
        let mut removed = 0;
        for table in [
            "rollups",
            "samples",
            "events",
            "speed_results",
            "diagnostic_results",
        ] {
            removed=tx.execute(&format!("DELETE FROM {table} WHERE rowid IN (SELECT rowid FROM {table} ORDER BY time LIMIT 5000)"),[]).map_err(|e|e.to_string())?;
            if removed > 0 {
                break;
            }
        }
        if removed == 0 {
            break;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}
#[derive(Serialize)]
pub struct Bucket {
    pub time: u64,
    pub down: Option<f64>,
    pub up: Option<f64>,
    pub latency: Option<f64>,
    pub rx: u64,
    pub tx: u64,
    pub samples: u64,
}
pub fn history(
    db: &Connection,
    since: u64,
    until: u64,
    target: &str,
) -> Result<Vec<Bucket>, String> {
    if since >= until || until - since > 365 * 86_400_000 {
        return Err("Invalid time range.".into());
    }
    let width = ((until - since) / 1000).max(60_000);
    let mut q=db.prepare("WITH data AS (
      SELECT time,COALESCE(down,0) ds,down IS NOT NULL dn,COALESCE(up,0) us,up IS NOT NULL un,
        CASE WHEN target=?3 THEN COALESCE(latency,0) ELSE 0 END ls,
        CASE WHEN target=?3 AND latency IS NOT NULL THEN 1 ELSE 0 END ln,
        COALESCE(rx_delta,0) rx,COALESCE(tx_delta,0) tx,1 n FROM samples WHERE time>=?1 AND time<=?2
      UNION ALL
      SELECT time,down_sum,down_n,up_sum,up_n,CASE WHEN target=?3 THEN latency_sum ELSE 0 END,
        CASE WHEN target=?3 THEN latency_n ELSE 0 END,rx,tx,n FROM rollups WHERE time>=?1 AND time<=?2
    ) SELECT (time/?4)*?4, SUM(ds)/NULLIF(SUM(dn),0),SUM(us)/NULLIF(SUM(un),0),
      SUM(ls)/NULLIF(SUM(ln),0),SUM(rx),SUM(tx),SUM(n)
      FROM data GROUP BY (time/?4) ORDER BY 1").map_err(|e|e.to_string())?;
    let rows = q
        .query_map(params![since, until, target, width], |r| {
            Ok(Bucket {
                time: r.get(0)?,
                down: r.get(1)?,
                up: r.get(2)?,
                latency: r.get(3)?,
                rx: r.get(4)?,
                tx: r.get(5)?,
                samples: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_rollup_and_history() {
        let mut db = super::super::init_db(std::path::Path::new(":memory:")).unwrap();
        let t = now() - 2 * 86_400_000;
        let p = Point {
            time: t,
            down: Some(2.0),
            latency: Some(20.0),
            target: "example".into(),
            rx_delta: Some(100),
            ..Default::default()
        };
        write_samples(&mut db, &[p]).unwrap();
        maintain(&mut db, 30, 256).unwrap();
        let rows = history(&db, t - 60_000, now(), "example").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].down, Some(2.0));
        assert_eq!(rows[0].rx, 100);
        assert_eq!(rows[0].latency, Some(20.0));
    }
}
