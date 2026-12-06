-- Bootstrap roles for hosted PostgreSQL (run as cluster/database admin before migrations).
-- `orcinus_owner` owns schema objects; `orcinus_app` is the runtime application role
-- with NOBYPASSRLS so FORCE ROW LEVEL SECURITY applies unconditionally.

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'orcinus_owner') THEN
    CREATE ROLE orcinus_owner NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
  END IF;

  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'orcinus_app') THEN
    CREATE ROLE orcinus_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
  END IF;
END $$;

REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE, CREATE ON SCHEMA public TO orcinus_owner;
GRANT USAGE ON SCHEMA public TO orcinus_app;
