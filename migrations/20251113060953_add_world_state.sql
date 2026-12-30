-- Migration file: YYYYMMDDHHMMSS_add_world_state.sql

CREATE TABLE world_state (
    -- We use a 'dummy' ID. 1 is the only row we will ever have.
                             id INT PRIMARY KEY NOT NULL,

    -- This is the timestamp of the server's first-ever launch.
                             world_start_time TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Insert the one and only row for our world.
INSERT INTO world_state (id) VALUES (1);