-- Migration file: YYYYMMDDHHMMSS_add_offsets_to_world_tiles.sql

ALTER TABLE world_tiles
    ADD COLUMN offset_x REAL NOT NULL DEFAULT 0.0,
    ADD COLUMN offset_y REAL NOT NULL DEFAULT 0.0,
    ADD COLUMN offset_z REAL NOT NULL DEFAULT 0.0,
    ADD COLUMN rotation_y REAL NOT NULL DEFAULT 0.0;