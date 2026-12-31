-- Exam Commons: initialize an empty database. Maintain the current schema here.

create schema archive;
revoke all on schema archive from public;

create table archive.users (
    id uuid primary key,
    username text not null,
    display_name text,
    avatar_id uuid,
    bio text,
    role text not null default 'MEMBER' check (role in ('MEMBER', 'REVIEWER', 'ADMIN')),
    status text not null default 'ACTIVE' check (status in ('ACTIVE', 'DISABLED')),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create unique index username_unique on archive.users (lower(username));

create table archive.institutions (
    id uuid primary key default gen_random_uuid(),
    name text not null check (btrim(name) <> ''),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);

create table archive.departments (
    id uuid primary key default gen_random_uuid(),
    name text not null check (btrim(name) <> ''),
    institution_id uuid not null references archive.institutions,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create index departments_institution on archive.departments (institution_id);

create table archive.courses (
    id uuid primary key default gen_random_uuid(),
    name text not null check (btrim(name) <> ''),
    code text check (btrim(code) <> ''),
    year integer check (year between 1000 and 9999),
    term text check (term in ('Spring', 'Fall')),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    department_id uuid not null references archive.departments
);
create index courses_department on archive.courses (department_id);
create index courses_name on archive.courses (name);
create index courses_code on archive.courses (code) where code is not null;

create table archive.course_follows (
    user_id uuid not null references archive.users on delete cascade,
    course_id uuid not null references archive.courses on delete cascade,
    created_at timestamptz not null default now(),
    primary key (user_id, course_id)
);
create index course_follows_course on archive.course_follows (course_id);

create table archive.objects (
    id uuid primary key,
    kind text not null check (kind in ('questions','papers','solutions','tags','sources','reviews','question-relations','assets')),
    owner_id uuid references archive.users,
    current_revision_id uuid,
    status text check (status in ('DRAFT','PUBLISHED','WITHDRAWN')),
    access_level text not null default 'PUBLIC' check (access_level in ('PUBLIC','REGISTERED','REVIEWER','PRIVATE')),
    data jsonb not null default '{}' check (jsonb_typeof(data) = 'object'),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    check ((kind in ('questions','papers','solutions')) = (status is not null and current_revision_id is not null)),
    constraint objects_nonversioned_owner_required check (
        kind in ('questions','papers','solutions') or owner_id is not null
    ),
    constraint assets_location_check check (
        kind <> 'assets' or (
            num_nonnulls(data->>'storage_key', data->>'url') = 1
            and (data->>'storage_key' is null or
                 num_nonnulls(data->>'filename', data->>'mime_type', data->>'size', data->>'sha256') = 4)
        )
    )
);
create index objects_kind on archive.objects (kind, created_at desc, id);
create unique index tag_name_unique on archive.objects (lower(data->>'name')) where kind = 'tags';
create index object_question_revision on archive.objects ((data->>'question_revision_id')) where kind = 'solutions';
create index object_target on archive.objects ((data#>>'{target,target_id}')) where kind = 'reviews';
alter table archive.users add foreign key (avatar_id) references archive.objects deferrable;

alter table archive.objects add constraint objects_id_kind_key unique (id, kind);

create table archive.revisions (
    id uuid primary key,
    object_id uuid not null references archive.objects,
    version int not null check (version > 0),
    content jsonb not null check (jsonb_typeof(content) = 'object'),
    change_summary text,
    created_by uuid not null references archive.users,
    created_at timestamptz not null default now(),
    course_id uuid references archive.courses,
    object_kind text not null,
    constraint revisions_object_kind_fkey foreign key (object_id, object_kind) references archive.objects (id, kind),
    constraint revisions_paper_course_check check ((object_kind = 'papers') = (course_id is not null)),
    unique (object_id, version),
    unique (object_id, id)
);
create index revisions_course on archive.revisions (course_id) where course_id is not null;
alter table archive.objects add foreign key (id, current_revision_id)
    references archive.revisions (object_id, id) deferrable initially deferred;

create table archive.targets (
    id uuid primary key,
    revision_id uuid not null references archive.revisions,
    kind text not null check (kind = 'PAPER_ITEM')
);

-- References from an object or from an individual historical revision. A
-- historical reference is never retargeted when the referenced entity changes.
create table archive.dependencies (
    object_id uuid references archive.objects,
    revision_id uuid references archive.revisions,
    dependency_id uuid not null references archive.objects,
    dependency_revision_id uuid,
    foreign key (dependency_id, dependency_revision_id) references archive.revisions (object_id,id),
    check (num_nonnulls(object_id, revision_id) = 1),
    unique nulls not distinct (object_id, revision_id, dependency_id, dependency_revision_id)
);

create index dependencies_object on archive.dependencies (object_id) where object_id is not null;
create index dependencies_revision on archive.dependencies (revision_id) where revision_id is not null;
create index dependencies_link on archive.dependencies (dependency_id, revision_id);

create table archive.revision_sources (
    revision_id uuid not null references archive.revisions,
    source_id uuid not null references archive.objects,
    position bigint not null check (position > 0),
    primary key (revision_id, source_id),
    unique (revision_id, position)
);
create index revision_sources_source on archive.revision_sources (source_id);

create table archive.paper_progress (
    user_id uuid not null references archive.users,
    paper_id uuid not null references archive.objects,
    viewed boolean not null default false,
    primary key (user_id, paper_id)
);
create index paper_progress_paper on archive.paper_progress (paper_id);

create table archive.self_tests (
    id uuid primary key,
    created_by uuid not null references archive.users,
    name text not null check (btrim(name) <> ''),
    body text not null,
    course_id uuid not null references archive.courses,
    created_at timestamptz not null default clock_timestamp(),
    submitted_at timestamptz,
    answers jsonb not null default '[]' check (jsonb_typeof(answers) = 'array'),
    marked_item_ids uuid[] not null default '{}',
    grades jsonb not null default '[]' check (jsonb_typeof(grades) = 'array'),
    check (submitted_at is not null or grades = '[]'::jsonb)
);
create index self_tests_course on archive.self_tests (course_id);
create index self_tests_owner on archive.self_tests (created_by, created_at desc, id desc);

create table archive.self_test_items (
    id uuid primary key,
    self_test_id uuid not null references archive.self_tests on delete cascade,
    position integer not null check (position >= 0),
    number text,
    score numeric check (score >= 0),
    node_scores jsonb not null default '[]' check (jsonb_typeof(node_scores) = 'array'),
    question_revision_id uuid not null references archive.revisions,
    option_layouts jsonb not null default '[]' check (jsonb_typeof(option_layouts) = 'array'),
    unique (self_test_id, position)
);
create index self_test_items_revision on archive.self_test_items (question_revision_id);

create table archive.assignments (
    id uuid primary key,
    created_by uuid not null references archive.users,
    name text not null check (btrim(name) <> ''),
    course_id uuid not null references archive.courses,
    is_public boolean not null default false,
    body text not null,
    created_at timestamptz not null default clock_timestamp(),
    updated_at timestamptz not null default clock_timestamp()
);

create index assignments_public on archive.assignments (updated_at desc, id desc) where is_public;
create index assignments_owner on archive.assignments (created_by, updated_at desc, id desc);
create index assignments_course on archive.assignments (course_id);

create table archive.assignment_items (
    assignment_id uuid not null references archive.assignments on delete cascade,
    id uuid not null,
    position integer not null check (position >= 0),
    number text,
    question_revision_id uuid not null references archive.revisions,
    option_layouts jsonb not null default '[]' check (jsonb_typeof(option_layouts) = 'array'),
    notes text,
    primary key (id),
    unique (assignment_id, position)
);

create index assignment_items_revision on archive.assignment_items (question_revision_id);

create table archive.assignment_sources (
    assignment_id uuid not null references archive.assignments on delete cascade,
    source_id uuid not null references archive.objects,
    position integer not null check (position > 0),
    primary key (assignment_id, source_id),
    unique (assignment_id, position)
);

create index assignment_sources_source on archive.assignment_sources (source_id);

create table archive.uploads (
    id uuid primary key,
    owner_id uuid not null references archive.users,
    created_at timestamptz not null default now()
);

-- Temporary MCP state is deliberately excluded from archive snapshots.
create table archive.mcp_operation_plans (
    id uuid primary key default gen_random_uuid(),
    user_id uuid not null references archive.users on delete cascade,
    client_id uuid not null,
    operation text not null,
    payload jsonb not null,
    review jsonb not null,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null,
    consumed_at timestamptz
);
create index mcp_operation_plans_expiry on archive.mcp_operation_plans (expires_at);
alter table archive.mcp_operation_plans enable row level security;

create table archive.operation_idempotency (
    user_id uuid not null references archive.users on delete cascade,
    client_id uuid not null,
    operation text not null,
    key text not null,
    request_hash bytea not null,
    result jsonb,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null default (now() + interval '24 hours'),
    primary key (user_id, client_id, operation, key)
);
create index operation_idempotency_expiry on archive.operation_idempotency (expires_at);
alter table archive.operation_idempotency enable row level security;

-- Only the backend connects to the private archive schema.
revoke all on all tables in schema archive from public;
alter table archive.institutions enable row level security;
alter table archive.departments enable row level security;
alter table archive.courses enable row level security;
alter table archive.course_follows enable row level security;
alter table archive.revision_sources enable row level security;
alter table archive.paper_progress enable row level security;
alter table archive.self_tests enable row level security;
alter table archive.self_test_items enable row level security;
alter table archive.assignments enable row level security;
alter table archive.assignment_items enable row level security;
alter table archive.assignment_sources enable row level security;

-- Supabase roles and Storage are optional for plain PostgreSQL test databases.
do $$
begin
    if to_regrole('anon') is not null and to_regrole('authenticated') is not null then
        revoke all on all tables in schema archive from anon, authenticated;
    end if;

    -- The bucket remains private: the API issues short-lived, scoped signatures.
    if to_regclass('storage.buckets') is not null then
        insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
        values ('exam-commons', 'exam-commons', false, 52428800,
            array['image/jpeg','image/png','image/gif','image/webp','application/pdf',
                  'application/msword','application/vnd.openxmlformats-officedocument.wordprocessingml.document'])
        on conflict (id) do update set public = false, file_size_limit = excluded.file_size_limit,
            allowed_mime_types = excluded.allowed_mime_types;
    end if;
end;
$$;

-- The OAuth Server is dedicated to MCP. This setting is not part of the archive snapshot.
create schema if not exists archive_auth;
revoke all on schema archive_auth from public;

create table if not exists archive_auth.mcp_config (
    singleton boolean primary key default true check (singleton),
    resource text not null check (btrim(resource) <> '')
);
alter table archive_auth.mcp_config enable row level security;

create or replace function archive_auth.mcp_access_token(event jsonb)
returns jsonb language plpgsql stable security invoker set search_path = '' as $$
declare
    method text := event ->> 'authentication_method';
    oauth_client_id uuid := (event #>> '{claims,client_id}')::uuid;
    mcp_resource text;
begin
    -- A normal session refresh has no OAuth client ID.
    if oauth_client_id is null and method is distinct from 'oauth_provider/authorization_code' then
        return event;
    end if;

    if method is null or method not in ('oauth_provider/authorization_code', 'token_refresh')
       or oauth_client_id is null or oauth_client_id = '00000000-0000-0000-0000-000000000000' then
        raise exception 'Unexpected OAuth token issuance';
    end if;

    select resource into strict mcp_resource from archive_auth.mcp_config;
    return jsonb_set(event, '{claims,aud}', to_jsonb(mcp_resource));
end;
$$;

revoke all on function archive_auth.mcp_access_token(jsonb) from public;

do $$
begin
    if exists (select 1 from pg_roles where rolname = 'supabase_auth_admin') then
        grant usage on schema archive_auth to supabase_auth_admin;
        grant select on archive_auth.mcp_config to supabase_auth_admin;
        grant execute on function archive_auth.mcp_access_token(jsonb) to supabase_auth_admin;
        drop policy if exists auth_hook_config_read on archive_auth.mcp_config;
        create policy auth_hook_config_read on archive_auth.mcp_config
            for select to supabase_auth_admin using (true);
    end if;
end
$$;
