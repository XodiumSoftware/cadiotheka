-- Remove the project description. Projects are small, reusable object designs,
-- so the 3D preview carries the intent and a written description is redundant.

ALTER TABLE projects DROP COLUMN description;
