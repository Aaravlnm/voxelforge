-- Migration file: YYYYMMDDHHMMSS_add_spawn_to_users.sql

ALTER TABLE users
    ADD COLUMN home_spawn_x INT NOT NULL DEFAULT 0,
    ADD COLUMN home_spawn_z INT NOT NULL DEFAULT 0;