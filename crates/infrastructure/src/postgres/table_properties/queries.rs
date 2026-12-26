//! Catalog queries. Column aliases are the serde field names of the types they fill.

pub(super) const TABLE_OID: &str = "\
SELECT c.oid::text
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'f')";

pub(super) const OVERVIEW: &str = "\
SELECT pg_get_userbyid(c.relowner) AS owner,
       coalesce(ts.spcname, (SELECT t.spcname FROM pg_database d JOIN pg_tablespace t ON t.oid = d.dattablespace
                             WHERE d.datname = current_database())) AS tablespace,
       obj_description(c.oid, 'pg_class') AS comment,
       CASE WHEN c.reltuples >= 0 THEN c.reltuples::bigint END AS estimated_rows,
       pg_relation_size(c.oid) AS table_bytes,
       pg_indexes_size(c.oid) AS index_bytes,
       CASE WHEN c.reltoastrelid <> 0 THEN pg_total_relation_size(c.reltoastrelid) END AS toast_bytes,
       pg_total_relation_size(c.oid) AS total_bytes,
       s.n_live_tup AS live_rows,
       s.n_dead_tup AS dead_rows,
       to_char(greatest(s.last_vacuum, s.last_autovacuum) AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI') AS last_vacuum,
       to_char(greatest(s.last_analyze, s.last_autoanalyze) AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI') AS last_analyze,
       greatest(0, extract(epoch FROM now() - greatest(s.last_analyze, s.last_autoanalyze)))::bigint
           AS seconds_since_analyze,
       s.n_mod_since_analyze AS changes_since_analyze
FROM pg_class c
LEFT JOIN pg_tablespace ts ON ts.oid = c.reltablespace
LEFT JOIN pg_stat_all_tables s ON s.relid = c.oid
WHERE c.oid = $1::text::oid";

pub(super) const COLUMNS: &str = "\
SELECT a.attname AS name,
       format_type(a.atttypid, a.atttypmod) AS data_type,
       NOT a.attnotnull AS nullable,
       pg_get_expr(d.adbin, d.adrelid) AS \"default\",
       CASE a.attidentity WHEN 'a' THEN 'ALWAYS' WHEN 'd' THEN 'BY DEFAULT' END AS identity,
       a.attgenerated <> '' AS generated,
       CASE WHEN a.attcollation <> 0 AND a.attcollation <> t.typcollation
            THEN quote_ident(cn.nspname) || '.' || quote_ident(co.collname) END AS collation,
       col_description(a.attrelid, a.attnum) AS comment
FROM pg_attribute a
JOIN pg_type t ON t.oid = a.atttypid
LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
LEFT JOIN pg_collation co ON co.oid = a.attcollation
LEFT JOIN pg_namespace cn ON cn.oid = co.collnamespace
WHERE a.attrelid = $1::text::oid AND a.attnum > 0 AND NOT a.attisdropped
ORDER BY a.attnum";

pub(super) const CONSTRAINTS: &str = "\
SELECT c.conname AS name,
       CASE c.contype WHEN 'p' THEN 'primary_key' WHEN 'u' THEN 'unique' WHEN 'c' THEN 'check'
                      ELSE 'exclude' END AS kind,
       pg_get_constraintdef(c.oid) AS definition,
       c.condeferrable AS deferrable,
       c.condeferred AS initially_deferred,
       c.convalidated AS validated,
       obj_description(c.oid, 'pg_constraint') AS comment,
       am.amname AS index_method
FROM pg_constraint c
LEFT JOIN pg_class i ON i.oid = c.conindid
LEFT JOIN pg_am am ON am.oid = i.relam
WHERE c.conrelid = $1::text::oid AND c.contype IN ('p', 'u', 'c', 'x')
ORDER BY CASE c.contype WHEN 'p' THEN 0 WHEN 'u' THEN 1 WHEN 'c' THEN 2 ELSE 3 END, c.conname";

pub(super) const FOREIGN_KEYS: &str = "\
SELECT c.conname AS name,
       (SELECT json_agg(a.attname ORDER BY k.at) FROM unnest(c.conkey) WITH ORDINALITY k(num, at)
        JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.num) AS columns,
       n.nspname AS ref_schema,
       r.relname AS ref_table,
       (SELECT json_agg(a.attname ORDER BY k.at) FROM unnest(c.confkey) WITH ORDINALITY k(num, at)
        JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.num) AS ref_columns,
       CASE c.confupdtype WHEN 'r' THEN 'RESTRICT' WHEN 'c' THEN 'CASCADE' WHEN 'n' THEN 'SET NULL'
                          WHEN 'd' THEN 'SET DEFAULT' ELSE 'NO ACTION' END AS on_update,
       CASE c.confdeltype WHEN 'r' THEN 'RESTRICT' WHEN 'c' THEN 'CASCADE' WHEN 'n' THEN 'SET NULL'
                          WHEN 'd' THEN 'SET DEFAULT' ELSE 'NO ACTION' END AS on_delete,
       CASE c.confmatchtype WHEN 'f' THEN 'MATCH FULL' ELSE '' END AS match_clause,
       c.condeferrable AS deferrable,
       c.condeferred AS initially_deferred,
       c.convalidated AS validated,
       obj_description(c.oid, 'pg_constraint') AS comment,
       pg_get_constraintdef(c.oid) AS definition,
       c.conparentid <> 0 AS from_parent,
       EXISTS (SELECT 1 FROM pg_index i
               WHERE i.indrelid = c.conrelid AND i.indisvalid AND i.indpred IS NULL
                 AND (string_to_array(i.indkey::text, ' ')::int2[])[1:cardinality(c.conkey)] @> c.conkey) AS indexed
FROM pg_constraint c
JOIN pg_class r ON r.oid = c.confrelid
JOIN pg_namespace n ON n.oid = r.relnamespace
WHERE c.conrelid = $1::text::oid AND c.contype = 'f'
ORDER BY c.conname";

pub(super) const INBOUND: &str = "\
SELECT c.conname AS name,
       n.nspname AS schema,
       t.relname AS table,
       (SELECT json_agg(a.attname ORDER BY k.at) FROM unnest(c.conkey) WITH ORDINALITY k(num, at)
        JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.num) AS columns,
       (SELECT json_agg(a.attname ORDER BY k.at) FROM unnest(c.confkey) WITH ORDINALITY k(num, at)
        JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.num) AS ref_columns,
       CASE c.confdeltype WHEN 'r' THEN 'RESTRICT' WHEN 'c' THEN 'CASCADE' WHEN 'n' THEN 'SET NULL'
                          WHEN 'd' THEN 'SET DEFAULT' ELSE 'NO ACTION' END AS on_delete
FROM pg_constraint c
JOIN pg_class t ON t.oid = c.conrelid
JOIN pg_namespace n ON n.oid = t.relnamespace
WHERE c.confrelid = $1::text::oid AND c.contype = 'f' AND c.conparentid = 0
ORDER BY n.nspname, t.relname, c.conname";

pub(super) const INDEXES: &str = "\
SELECT ic.relname AS name,
       pg_get_indexdef(i.indexrelid) AS definition,
       am.amname AS method,
       obj_description(i.indexrelid, 'pg_class') AS comment,
       i.indisprimary AS primary,
       i.indisvalid AS valid,
       (SELECT c.conname FROM pg_constraint c
        WHERE c.conindid = i.indexrelid AND c.conrelid = i.indrelid AND c.contype IN ('p', 'u', 'x')
        LIMIT 1) AS constraint,
       pg_relation_size(i.indexrelid) AS bytes,
       s.idx_scan AS scans
FROM pg_index i
JOIN pg_class ic ON ic.oid = i.indexrelid
JOIN pg_am am ON am.oid = ic.relam
LEFT JOIN pg_stat_all_indexes s ON s.indexrelid = i.indexrelid
WHERE i.indrelid = $1::text::oid
ORDER BY i.indisprimary DESC, ic.relname";

pub(super) const TRIGGERS: &str = "\
SELECT t.tgname AS name,
       pg_get_triggerdef(t.oid) AS definition,
       CASE t.tgenabled WHEN 'D' THEN 'disabled' WHEN 'R' THEN 'replica' WHEN 'A' THEN 'always'
                        ELSE 'origin' END AS mode,
       obj_description(t.oid, 'pg_trigger') AS comment,
       t.tgconstraint <> 0 AS is_constraint,
       t.tgparentid <> 0 AS from_parent
FROM pg_trigger t
WHERE t.tgrelid = $1::text::oid AND NOT t.tgisinternal
ORDER BY t.tgname";

/// Every column, with nulls for those the server has no statistics on. A partitioned table only has
/// statistics that cover its partitions (`inherited`).
pub(super) const STATISTICS: &str = "\
SELECT a.attname AS column,
       s.null_frac AS null_fraction,
       CASE WHEN s.n_distinct < 0 THEN round((-s.n_distinct * greatest(c.reltuples, 0))::numeric)
            ELSE s.n_distinct::numeric END AS \"distinct\",
       s.avg_width AS average_width,
       coalesce((SELECT json_agg(json_build_object('value', left(m.value, 120), 'fraction', m.fraction))
                 FROM unnest((s.most_common_vals::text::text[])[1:10], s.most_common_freqs[1:10])
                      AS m(value, fraction)), '[]') AS common_values,
       greatest(coalesce(cardinality(h.bounds), 0) - 1, 0) AS histogram_buckets,
       left(h.bounds[1], 120) AS histogram_first,
       left(h.bounds[cardinality(h.bounds)], 120) AS histogram_last
FROM pg_attribute a
JOIN pg_class c ON c.oid = a.attrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
LEFT JOIN LATERAL (SELECT * FROM pg_stats p
                   WHERE p.schemaname = n.nspname AND p.tablename = c.relname AND p.attname = a.attname
                   ORDER BY p.inherited LIMIT 1) s ON true
LEFT JOIN LATERAL (SELECT s.histogram_bounds::text::text[] AS bounds) h ON true
WHERE a.attrelid = $1::text::oid AND a.attnum > 0 AND NOT a.attisdropped
ORDER BY a.attnum";

pub(super) const ROW_SECURITY: &str = "\
SELECT c.relrowsecurity AS enabled, c.relforcerowsecurity AS forced
FROM pg_class c WHERE c.oid = $1::text::oid";

/// Direct grants. A role with some privileges it may pass on and some it may not gets two rows.
pub(super) const GRANTS: &str = "\
SELECT json_build_object(
           'role', CASE WHEN g.grantee = 0 THEN 'PUBLIC' ELSE pg_get_userbyid(g.grantee) END,
           'privileges', array_agg(DISTINCT g.privilege_type),
           'grantable', g.is_grantable) AS spec,
       CASE WHEN g.grantee = c.relowner THEN 'owner' ELSE 'direct' END AS origin,
       coalesce(r.rolsuper OR r.rolbypassrls, false)
           OR (g.grantee = c.relowner AND NOT c.relforcerowsecurity) AS bypasses_rls
FROM pg_class c
CROSS JOIN LATERAL aclexplode(coalesce(c.relacl, acldefault('r', c.relowner))) g
LEFT JOIN pg_roles r ON r.oid = g.grantee
WHERE c.oid = $1::text::oid
GROUP BY c.relowner, c.relforcerowsecurity, g.grantee, g.is_grantable, r.rolsuper, r.rolbypassrls
ORDER BY g.grantee <> c.relowner, g.grantee = 0, pg_get_userbyid(g.grantee), g.is_grantable DESC";

/// Members of the roles that hold a grant. Superusers and built-in roles would only add noise.
pub(super) const INHERITED_GRANTS: &str = "\
WITH RECURSIVE grants AS (
    SELECT g.grantee, array_agg(DISTINCT g.privilege_type) AS privileges
    FROM pg_class c
    CROSS JOIN LATERAL aclexplode(coalesce(c.relacl, acldefault('r', c.relowner))) g
    WHERE c.oid = $1::text::oid AND g.grantee <> 0
    GROUP BY g.grantee
), members AS (
    SELECT m.member, g.grantee AS via, g.privileges
    FROM grants g JOIN pg_auth_members m ON m.roleid = g.grantee
    UNION
    SELECT m.member, x.via, x.privileges
    FROM members x
    JOIN pg_roles holder ON holder.oid = x.member AND holder.rolinherit
    JOIN pg_auth_members m ON m.roleid = x.member
)
SELECT json_build_object('role', r.rolname, 'privileges', x.privileges, 'grantable', false) AS spec,
       'inherited' AS origin,
       pg_get_userbyid(x.via) AS via,
       r.rolbypassrls AS bypasses_rls
FROM members x
JOIN pg_roles r ON r.oid = x.member
WHERE r.rolinherit AND NOT r.rolsuper AND r.rolname !~ '^pg_'
ORDER BY r.rolname, pg_get_userbyid(x.via)
LIMIT 200";

pub(super) const POLICIES: &str = "\
SELECT p.polname AS name,
       p.polpermissive AS permissive,
       CASE p.polcmd WHEN 'r' THEN 'SELECT' WHEN 'a' THEN 'INSERT' WHEN 'w' THEN 'UPDATE'
                     WHEN 'd' THEN 'DELETE' ELSE 'ALL' END AS command,
       ARRAY(SELECT r.rolname FROM pg_roles r WHERE r.oid = ANY (p.polroles) ORDER BY r.rolname) AS roles,
       pg_get_expr(p.polqual, p.polrelid) AS using_expr,
       pg_get_expr(p.polwithcheck, p.polrelid) AS check_expr,
       obj_description(p.oid, 'pg_policy') AS comment
FROM pg_policy p
WHERE p.polrelid = $1::text::oid
ORDER BY p.polname";

pub(super) const ROLES: &str = "\
SELECT r.rolname::text AS role
FROM pg_roles r
WHERE r.rolname !~ '^pg_' AND $1::text IS NOT NULL
ORDER BY r.rolname
LIMIT 500";
