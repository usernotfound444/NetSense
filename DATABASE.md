# Database

SQLite is stored in the per-user application data directory. The optional command-line argument `--data-dir` accepts an absolute directory for isolated testing.

Versioned migrations create samples, minute rollups, events, settings, profiles, sessions, speed results and diagnostic summaries. Samples are written in batches. Raw samples older than one day are aggregated. Retention and the logical data budget remove older rows. SQLite may retain free pages in its files for reuse, so the physical file size can exceed the logical budget.

Backups use SQLite's backup API. Restore validates the schema version and integrity, creates a safety backup and requires confirmation. Delete history leaves settings and profiles intact.
