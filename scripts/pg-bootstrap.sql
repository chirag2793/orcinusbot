-- Bootstrap roles for hosted PostgreSQL (run as cluster/database admin before migrations).
-- `uggla_owner` owns schema objects; `uggla_app` is the runtime application role
-- with NOBYPASSRLS so FORCE ROW LEVEL SECURITY applies unconditionally.

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uggla_owner') THEN
    CREATE ROLE uggla_owner NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
  END IF;

  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uggla_app') THEN
    CREATE ROLE uggla_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
  END IF;
END $$;

REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE, CREATE ON SCHEMA public TO uggla_owner;
GRANT USAGE ON SCHEMA public TO uggla_app;
