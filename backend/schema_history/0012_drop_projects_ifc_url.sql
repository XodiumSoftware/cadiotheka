-- Remove the retired `ifc_url` column from projects.
--
-- IFC models moved to the project_versions table, where each version stores its
-- own R2 object key. Nothing has read or written this column since, and project
-- rows are selected by an explicit column list, so dropping it is safe.
ALTER TABLE projects DROP COLUMN ifc_url;
