CREATE TRIGGER IF NOT EXISTS "${schema}"."${name}_insert"
  AFTER INSERT ON "${table}"
BEGIN
  INSERT INTO "${index}" (id, geometry) VALUES (new.rowid, new."${column}");
END;
CREATE TRIGGER IF NOT EXISTS "${schema}"."${name}_delete"
  AFTER DELETE ON "${table}"
BEGIN
  DELETE FROM "${index}" WHERE id = old.rowid;
END;
CREATE TRIGGER IF NOT EXISTS "${schema}"."${name}_update"
  AFTER UPDATE ON "${table}"
BEGIN
  -- Replaces any existing entry. Goes first, as it fails on invalid geometries
  INSERT INTO "${index}" (id, geometry) VALUES (new.rowid, new."${column}");
  DELETE FROM "${index}" WHERE id = old.rowid AND old.rowid <> new.rowid;
END;
