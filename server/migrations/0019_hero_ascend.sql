-- Transcendence steps 6-9 (stored 1-4; 0 = none) above T5.
ALTER TABLE heroes ADD COLUMN ascend bigint NOT NULL DEFAULT 0 CHECK (ascend BETWEEN 0 AND 4);
